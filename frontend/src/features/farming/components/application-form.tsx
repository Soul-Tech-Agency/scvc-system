"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueries, useQuery, useQueryClient } from "@tanstack/react-query";
import { ChevronRight, CircleAlert, Info, Plus } from "lucide-react";
import { parseAsInteger, useQueryState } from "nuqs";
import { useEffect, useId, useMemo, useRef, useState, type RefObject } from "react";
import {
  useFieldArray,
  useForm,
  useFormState,
  useWatch,
  type UseFormReturn,
} from "react-hook-form";

import { AreaInput, ECHO_DELAY_MS } from "@/components/shared/area-input";
import { DateInput } from "@/components/shared/date-input";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/formatted-values";
import {
  HARVESTS_NO_PERMISSION,
  HARVEST_PAGE_SIZE,
  HarvestSelect,
} from "@/components/shared/harvest-select";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import {
  PLANTINGS_NO_PERMISSION,
  PLANTING_CLEARED_TEXT,
  PlantingCombobox,
  pickHarvestInProgress,
} from "@/components/shared/planting-picker";
import {
  PRODUCTS_NO_PERMISSION,
  ProductCombobox,
} from "@/components/shared/product-combobox";
import { TextLink } from "@/components/shared/text-link";
import { QuantityInput } from "@/components/shared/quantity-input";
import {
  StepForm,
  type StepDefinition,
  type StepSubmitContext,
} from "@/components/shared/step-form";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from "@/components/ui/collapsible";
import { Input } from "@/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { getActiveCompanyId } from "@/lib/active-company";
import { ApiError, isApiError } from "@/lib/api/api-error";
import {
  ALREADY_SAVED_MESSAGE,
  REGISTER_KEY_ERRORS,
  RENEWED_CODE,
  isFirstAnswerLost,
  useRegisterKey,
} from "@/lib/api/register-key";
import type { ApiErrorOptions } from "@/lib/form-errors";
import type { NumberFieldValue } from "@/lib/form-schemas";
import { formatMoney } from "@/lib/formatters";
import { todayInBrasilia } from "@/lib/period";
import {
  harvestKeys,
  harvestListQueryOptions,
  type Harvest,
} from "@/lib/records/harvests";
import {
  plantingKeys,
  plantingName,
  plantingQueryOptions,
  type Planting,
} from "@/lib/records/plantings";
import { productKeys } from "@/lib/records/products";
import { stockBalanceListQueryOptions } from "@/lib/records/stock-balances";
import {
  AREA_UNITS,
  defaultDoseUnit,
  doseUnits,
  dosePerPump,
  formatArea,
  formatDose,
  formatHundredths,
  formatQuantity,
  isAreaUnit,
  isProductUnit,
  productUnitSymbol,
  pumps,
  type AreaUnit,
  type DoseUnit,
} from "@/lib/units";
import { useDebouncedCallback } from "@/lib/use-debounced-callback";
import { useFormRouter } from "@/lib/use-form-router";
import { useRegisterOutcome } from "@/lib/use-register-outcome";

import { REGISTER_APPLICATION_PATH, useRegisterApplication } from "../api/applications";
import { machineKeys } from "../api/keys";
import { useMachines } from "../api/machines";
import { OPERATIONS, OPERATION_LABELS, REMOVED_FIELD_LABEL, REMOVED_HARVEST_LABEL } from "../lib/labels";
import { FARMING_PATHS, applicationPath } from "../lib/paths";
import { useFillFromPlanting, usePresetPlanting } from "../lib/use-preset-planting";
import {
  EMPTY_ITEM,
  MAX_ITEMS,
  applicationFormSchema,
  itemQuantity,
  itemSuggestion,
  type ApplicationFormInput,
  type ApplicationFormValues,
} from "../schemas/application-schema";
import { NO_STOCK_COST } from "./item-parts";
import { PlantingExpensesWarning } from "./planting-expenses-warning";
import { PlantingDialog } from "@/components/shared/planting-dialog";

const NEW_HARVEST_PATH = "/estoque/safras/nova";

export const APPLICATION_FORM_TEXTS = {
  title: "Registrar aplicação",
  list: "Aplicações",
  submit: "Registrar aplicação",
  pending: "Registrando…",
  another: "Registrar e repetir em outro talhão",
  done: "Aplicação registrada.",
  anotherAnnouncement: "Aplicação registrada. Escolha o próximo talhão.",
  stepPlace: "O talhão e a data",
  stepProducts: "Produtos",
  startHelp: "Os produtos saem do estoque no começo deste dia.",
  details: "Mais detalhes (opcional)",
  detailsSummary:
    "Fim · área aplicada · operação · máquina · área por bomba · observações",
  areaHelp:
    "Começa com a área plantada do talhão. Mude se aplicou em só uma parte.",
  pumpHelp:
    "Quanto uma bomba do pulverizador cobre. Com isso a tela mostra a dose por bomba e quantas bombas foram.",
  noOperation: "Não informar",
  machineHelp: "Só para consulta. O custo do talhão não muda.",
  doseUnit: "As doses são por",
  changeArea: "Mudar área",
  add: "Adicionar produto",
  maxItems: "No máximo 50 produtos.",
  alreadyIn: "Já está na aplicação",
  refresh: "Atualizar listas",
  unknownUnit: "Escolha o produto primeiro.",
  noHarvest: "Nenhuma safra encontrada.",
  createHarvest: "Cadastrar safra",
  addPlanting: "Adicionar plantio",
};

const DOSE_AREA_UNITS: readonly AreaUnit[] = [
  "alqueire_paulista",
  "hectare",
  "alqueire_mineiro",
];

const API_FIELDS: ApiErrorOptions<ApplicationFormInput>["fields"] = {
  planting_id: "planting",
  started_on: "startedOn",
  ended_on: "endedOn",
  applied_area_m2: "appliedArea",
  area_per_pump_m2: "areaPerPump",
  operation: "operation",
  machine_id: "machine",
  notes: "notes",
  ...Object.fromEntries(
    Array.from({ length: MAX_ITEMS }, (_, index) => [
      [`items.${index}.product_id`, `items.${index}.product` as const],
      [`items.${index}.dose_per_area`, `items.${index}.dose` as const],
      [`items.${index}.quantity`, `items.${index}.quantity` as const],
    ]).flat(),
  ),
};

const API_ERRORS: ApiErrorOptions<ApplicationFormInput> = {
  fields: API_FIELDS,
  codes: {
    field_removed: "planting",
    insufficient_stock: "none",
    not_found: "none",
    forbidden: "alert",
    conflict: "toast",
    ...REGISTER_KEY_ERRORS,
  },
};

function defaultsOf(
  today: string,
  preset: Planting | null,
): ApplicationFormInput {
  return {
    harvest: preset?.harvest_id ?? null,
    planting: preset?.id ?? null,
    plantedArea: preset?.planted_area_m2 ?? null,
    startedOn: today,
    endedOn: "",
    appliedArea: preset?.planted_area_m2 ?? null,
    areaTyped: false,
    operation: "none",
    machine: "none",
    areaPerPump: null,
    notes: "",
    doseAreaUnit: "alqueire_paulista",
    items: [EMPTY_ITEM],
  };
}

function divideHalfUp(numerator: bigint, denominator: bigint): bigint {
  return (numerator * BigInt(2) + denominator) / (denominator * BigInt(2));
}

type Balance = { quantity: number; value: number };

type BalanceState = { balance: Balance | null; loading: boolean };

function useBalances(
  productIds: readonly (string | null)[],
  allowed: boolean,
): BalanceState[] {
  return useQueries({
    queries: productIds.map((productId) => ({
      ...stockBalanceListQueryOptions({
        product_id: productId ?? "",
        company_stock: true,
        per_page: 100,
      }),
      enabled: allowed && productId !== null,
    })),
    combine: (results) =>
      results.map((result) => {
        const rows = result.data?.data;
        if (!rows) return { balance: null, loading: result.isLoading };
        return {
          balance: {
            quantity: rows.reduce((sum, row) => sum + row.quantity, 0),
            value: rows.reduce((sum, row) => sum + row.value, 0),
          },
          loading: false,
        };
      }),
  });
}

function itemCost(
  quantity: NumberFieldValue,
  balance: Balance | null,
): number | null {
  return balance && typeof quantity === "number"
    ? estimatedCost(quantity, balance)
    : null;
}

function estimatedCost(quantity: number, balance: Balance): number | null {
  if (balance.quantity <= 0) return null;
  return Number(
    divideHalfUp(
      BigInt(quantity) * BigInt(balance.value),
      BigInt(balance.quantity),
    ),
  );
}

type ApplicationForm = UseFormReturn<
  ApplicationFormInput,
  unknown,
  ApplicationFormValues
>;

export function insufficientItem(message: string, names: readonly (string | undefined)[]): number {
  let found = -1;
  names.forEach((name, index) => {
    if (!name || !message.includes(name)) return;
    if (found < 0 || name.length > (names[found] ?? "").length) found = index;
  });
  return found;
}

function describedBy(base: string | undefined, extra: readonly (string | false)[]): string | undefined {
  return [base, ...extra].filter(Boolean).join(" ") || undefined;
}

function doseDisplayUnit(text: string): string {
  return text.split(/\s/).at(-1) ?? "";
}

function ItemFields({
  form,
  index,
  canRemove,
  onRemove,
  chosen,
  stock,
  canSeeStock,
  productNames,
}: {
  form: ApplicationForm;
  index: number;
  canRemove: boolean;
  onRemove: () => void;
  chosen: readonly string[];
  stock: BalanceState;
  canSeeStock: boolean;
  productNames: RefObject<Map<string, string>>;
}) {
  const item = useWatch({ control: form.control, name: `items.${index}` });
  const appliedArea = useWatch({ control: form.control, name: "appliedArea" });
  const areaPerPump = useWatch({ control: form.control, name: "areaPerPump" });
  const doseAreaUnit = useWatch({
    control: form.control,
    name: "doseAreaUnit",
  });
  const { balance, loading } = stock;
  const productUnit = item.productUnit;
  const unit = productUnitSymbol(productUnit);
  const n = index + 1;
  const areaSymbol = AREA_UNITS[doseAreaUnit].symbol;
  const suggestion = itemSuggestion(item, { appliedArea, doseAreaUnit });
  const quantity = itemQuantity(item, { appliedArea, doseAreaUnit });
  const typedDose =
    typeof item.dose === "number" && item.dose > 0 ? item.dose : null;
  const echo =
    productUnit && typedDose !== null && item.doseUnit
      ? formatDose(typedDose, productUnit, doseAreaUnit)
      : null;
  const showEcho =
    echo !== null &&
    productUnit !== null &&
    doseDisplayUnit(formatDose(typedDose, productUnit)) !== item.doseUnit;
  const pumpDose =
    productUnit && typeof areaPerPump === "number"
      ? dosePerPump(typedDose, areaPerPump, doseAreaUnit)
      : null;
  const quantityValue = typeof quantity === "number" ? quantity : null;
  const cost = itemCost(quantity, balance);
  const zeroCost =
    balance !== null && balance.quantity > 0 && balance.value === 0;
  const lacking =
    balance && quantityValue !== null && quantityValue > balance.quantity
      ? quantityValue - balance.quantity
      : 0;
  const helpId = useId();
  const echoShown = showEcho && echo !== null;
  const pumpShown = pumpDose !== null && productUnit !== null;
  const suggestionShown =
    item.quantityTyped && suggestion !== null && unit !== null && suggestion !== item.quantity;
  const stockShown = canSeeStock && item.product !== null && unit !== null;
  const liveText = [
    echoShown ? `= ${echo}` : null,
    pumpShown ? `Dose por bomba: ${formatDose(pumpDose, productUnit)}` : null,
    suggestionShown && unit ? `Sugerida pela dose: ${formatQuantity(suggestion, unit)}` : null,
    stockShown && unit && !loading ? `Disponível: ${formatQuantity(balance?.quantity ?? 0, unit)}` : null,
    stockShown && unit && lacking > 0 ? `Passa do saldo: faltam ${formatQuantity(lacking, unit)}.` : null,
    stockShown && !zeroCost && cost !== null ? `Custo estimado: ${formatMoney(cost)}` : null,
  ]
    .filter(Boolean)
    .join(". ");
  const [announcement, setAnnouncement] = useState("");
  const live = useDebouncedCallback(setAnnouncement, ECHO_DELAY_MS);
  useEffect(() => live.run(liveText), [live, liveText]);

  return (
    <li className="flex flex-col gap-3 surface p-3">
      <div className="flex items-center justify-between gap-2">
        <p className="text-sm font-medium">{`Item ${n}`}</p>
        {canRemove ? (
          <Button
            type="button"
            variant="ghost"
            size="sm"
            aria-label={`Remover o item ${n}`}
            onClick={onRemove}
            className="max-md:h-11"
          >
            Remover
          </Button>
        ) : null}
      </div>
      <FormField
        control={form.control}
        name={`items.${index}.product`}
        label={
          <>
            Produto <span className="sr-only">{`do item ${n}`}</span>
          </>
        }
        render={({ field, controlProps }) => (
          <ProductCombobox
            {...controlProps}
            ref={field.ref}
            value={field.value}
            excludeCategories={["grain"]}
            optionState={(product) =>
              product.id !== field.value && chosen.includes(product.id)
                ? { disabled: true, note: APPLICATION_FORM_TEXTS.alreadyIn }
                : undefined
            }
            onChange={(next, product) => {
              const nextUnit =
                product && isProductUnit(product.unit) ? product.unit : null;
              if (product?.name && next)
                productNames.current.set(next, product.name);
              if (nextUnit !== form.getValues(`items.${index}.productUnit`)) {
                form.setValue(`items.${index}.productUnit`, nextUnit);
                form.setValue(`items.${index}.dose`, null);
                form.setValue(`items.${index}.quantity`, null);
                form.setValue(`items.${index}.quantityTyped`, false);
              }
              form.setValue(
                `items.${index}.doseUnit`,
                nextUnit ? defaultDoseUnit(nextUnit, product?.category) : null,
              );
              field.onChange(next);
            }}
            onBlur={field.onBlur}
          />
        )}
      />
      <div className="grid grid-cols-1 gap-3 *:min-w-0 md:grid-cols-2">
        <div className="flex flex-col gap-1">
          <FormField
            control={form.control}
            name={`items.${index}.dose`}
            label={
              <>
                Dose <span className="sr-only">{`do item ${n}`}</span>
              </>
            }
            note={
              <span className="text-sm text-muted-foreground">{`por ${areaSymbol}`}</span>
            }
            render={({ field, controlProps }) =>
              productUnit && item.doseUnit ? (
                <QuantityInput<DoseUnit>
                  {...controlProps}
                  aria-describedby={describedBy(controlProps["aria-describedby"], [
                    echoShown && `${helpId}-echo`,
                    pumpShown && `${helpId}-pump`,
                  ])}
                  unitLabel={`Unidade da dose do item ${n}`}
                  ref={field.ref}
                  name={field.name}
                  unit={item.doseUnit}
                  units={doseUnits(productUnit)}
                  onUnitChange={(next) =>
                    form.setValue(`items.${index}.doseUnit`, next)
                  }
                  value={field.value}
                  onChange={field.onChange}
                  onBlur={field.onBlur}
                />
              ) : (
                <Input
                  {...controlProps}
                  ref={field.ref}
                  name={field.name}
                  value=""
                  placeholder={APPLICATION_FORM_TEXTS.unknownUnit}
                  disabled
                  readOnly
                />
              )
            }
          />
          {echoShown ? (
            <p id={`${helpId}-echo`} className="text-sm text-muted-foreground tabular-nums">{`= ${echo}`}</p>
          ) : null}
          {pumpShown ? (
            <p id={`${helpId}-pump`} className="text-sm text-muted-foreground tabular-nums">{`Dose por bomba: ${formatDose(pumpDose, productUnit)}`}</p>
          ) : null}
        </div>
        <div className="flex flex-col gap-1">
          <FormField
            control={form.control}
            name={`items.${index}.quantity`}
            label={
              <>
                Quantidade usada{" "}
                <span className="sr-only">{`do item ${n}`}</span>
              </>
            }
            render={({ field, controlProps }) =>
              unit ? (
                <QuantityInput
                  {...controlProps}
                  aria-describedby={describedBy(controlProps["aria-describedby"], [
                    suggestionShown && `${helpId}-suggestion`,
                    stockShown && `${helpId}-stock`,
                  ])}
                  ref={field.ref}
                  name={field.name}
                  unit={unit}
                  value={quantity}
                  onChange={(next) => {
                    form.setValue(`items.${index}.quantityTyped`, true);
                    field.onChange(next);
                  }}
                  onBlur={field.onBlur}
                />
              ) : (
                <Input
                  {...controlProps}
                  ref={field.ref}
                  name={field.name}
                  value=""
                  disabled
                  readOnly
                />
              )
            }
          />
          {suggestionShown && suggestion !== null && unit ? (
            <p id={`${helpId}-suggestion`} className="flex flex-wrap items-center gap-x-2 text-sm text-muted-foreground">
              <span className="tabular-nums">{`Sugerida pela dose: ${formatQuantity(suggestion, unit)}`}</span>
              <Button
                type="button"
                variant="link"
                size="sm"
                className="h-auto p-0 max-md:min-h-11"
                onClick={() => {
                  form.setValue(`items.${index}.quantityTyped`, false);
                  form.setValue(`items.${index}.quantity`, null);
                  void form.trigger(`items.${index}.quantity`);
                }}
              >
                {`Usar ${formatQuantity(suggestion, unit)}`}
              </Button>
            </p>
          ) : null}
          {stockShown && unit ? (
            <div id={`${helpId}-stock`} className="flex flex-col text-sm text-muted-foreground tabular-nums">
              {loading ? (
                <Skeleton className="h-4 w-32" />
              ) : (
                <span>{`Disponível: ${formatQuantity(balance?.quantity ?? 0, unit)}`}</span>
              )}
              {lacking > 0 ? (
                <span className="inline-flex items-center gap-1 text-warning">
                  <CircleAlert aria-hidden="true" className="size-4" />
                  {`Passa do saldo: faltam ${formatQuantity(lacking, unit)}.`}
                </span>
              ) : null}
              {zeroCost ? (
                <span className="inline-flex items-center gap-1 text-warning">
                  <CircleAlert aria-hidden="true" className="size-4" />
                  {NO_STOCK_COST}
                </span>
              ) : cost !== null ? (
                <span>
                  Custo estimado: <Money value={cost} />
                </span>
              ) : null}
            </div>
          ) : null}
          <p role="status" className="sr-only">
            {announcement}
          </p>
        </div>
      </div>
    </li>
  );
}

function ItemsField({
  form,
  missing,
  onRefresh,
  planting,
  onChangeArea,
  productNames,
}: {
  form: ApplicationForm;
  missing: { message: string; refresh: boolean } | null;
  onRefresh: () => void;
  planting: Planting | null;
  onChangeArea: () => void;
  productNames: RefObject<Map<string, string>>;
}) {
  const { fields, append, remove } = useFieldArray({
    control: form.control,
    name: "items",
  });
  const items = useWatch({ control: form.control, name: "items" });
  const appliedArea = useWatch({ control: form.control, name: "appliedArea" });
  const plantedArea = useWatch({ control: form.control, name: "plantedArea" });
  const areaPerPump = useWatch({ control: form.control, name: "areaPerPump" });
  const doseAreaUnit = useWatch({
    control: form.control,
    name: "doseAreaUnit",
  });
  const canSeeStock = useCan("stock_balance:read");
  const canCancel = useCan("field_application:delete");
  const stocks = useBalances(
    items.map((item) => item.product),
    canSeeStock,
  );
  const [announcement, setAnnouncement] = useState("");
  const chosen = items
    .map((item) => item.product)
    .filter((id): id is string => id !== null);
  const pumpCount =
    typeof areaPerPump === "number" && typeof appliedArea === "number"
      ? pumps(appliedArea, areaPerPump)
      : null;
  const costs = items.map((item, index) =>
    itemCost(
      itemQuantity(item, { appliedArea, doseAreaUnit }),
      stocks[index]?.balance ?? null,
    ),
  );
  const estimate =
    canSeeStock && costs.length > 0 && costs.every((cost) => cost !== null)
      ? costs.reduce<number>((sum, cost) => sum + (cost ?? 0), 0)
      : null;

  return (
    <div className="flex flex-col gap-4">
      {missing ? (
        <Alert variant="destructive" data-form-alert tabIndex={-1}>
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>{missing.message}</p>
            {missing.refresh ? (
              <Button
                type="button"
                variant="outline"
                className="text-foreground"
                onClick={onRefresh}
              >
                {APPLICATION_FORM_TEXTS.refresh}
              </Button>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      <div className="flex flex-col gap-1 text-sm">
        <p className="flex flex-wrap items-center gap-x-2">
          <span>
            {`${planting ? plantingName(planting) : ""} · área aplicada: ${
              typeof appliedArea === "number" && appliedArea === plantedArea ? "o talhão inteiro, " : ""
            }`}
            <span className="tabular-nums">
              {typeof appliedArea === "number"
                ? formatArea(appliedArea, "hectare")
                : "—"}
            </span>
          </span>
          <Button
            type="button"
            variant="link"
            className="h-auto p-0 max-md:min-h-11"
            onClick={onChangeArea}
          >
            {APPLICATION_FORM_TEXTS.changeArea}
          </Button>
        </p>
        {pumpCount !== null && typeof areaPerPump === "number" ? (
          <p className="tabular-nums">{`Bombas: ${formatHundredths(pumpCount)} (cada uma cobre ${formatArea(areaPerPump, "hectare")})`}</p>
        ) : null}
      </div>
      <FormField
        control={form.control}
        name="doseAreaUnit"
        label={APPLICATION_FORM_TEXTS.doseUnit}
        render={({ field, controlProps }) => (
          <Select
            value={field.value}
            onValueChange={(next) => isAreaUnit(next) && field.onChange(next)}
          >
            <SelectTrigger
              {...controlProps}
              ref={field.ref}
              className="w-full max-md:h-11 md:w-64"
            >
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {DOSE_AREA_UNITS.map((unit) => (
                <SelectItem key={unit} value={unit}>
                  {AREA_UNITS[unit].name}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
      />
      <ul
        aria-label={APPLICATION_FORM_TEXTS.stepProducts}
        className="flex flex-col gap-3"
      >
        {fields.map((row, index) => (
          <ItemFields
            key={row.id}
            form={form}
            index={index}
            canRemove={fields.length > 1}
            chosen={chosen}
            stock={stocks[index] ?? { balance: null, loading: false }}
            canSeeStock={canSeeStock}
            productNames={productNames}
            onRemove={() => {
              remove(index);
              const left = fields.length - 1;
              setAnnouncement(
                `Item ${index + 1} removido. ${left === 1 ? "1 item" : `${left} itens`}.`,
              );
              window.setTimeout(
                () =>
                  form.setFocus(
                    `items.${Math.max(Math.min(index, left - 1), 0)}.product`,
                  ),
                0,
              );
            }}
          />
        ))}
      </ul>
      <div className="flex flex-wrap items-center gap-3">
        <Button
          type="button"
          variant="outline"
          disabled={fields.length >= MAX_ITEMS}
          onClick={() => {
            append(EMPTY_ITEM, { focusName: `items.${fields.length}.product` });
            setAnnouncement(`Item ${fields.length + 1} adicionado.`);
          }}
          className="max-md:w-full"
        >
          <Plus aria-hidden="true" data-icon="inline-start" />
          {APPLICATION_FORM_TEXTS.add}
        </Button>
        {fields.length >= MAX_ITEMS ? (
          <span className="text-sm text-muted-foreground">
            {APPLICATION_FORM_TEXTS.maxItems}
          </span>
        ) : null}
      </div>
      {estimate !== null ? (
        <p className="text-sm font-medium">
          Custo estimado da aplicação: <Money value={estimate} />
        </p>
      ) : null}
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>
          {`Ao registrar, os produtos saem do estoque da fazenda ao custo médio de cada um e o custo vai para ${
            planting
              ? `${planting.field_name ?? REMOVED_FIELD_LABEL} em ${planting.harvest_name ?? REMOVED_HARVEST_LABEL}`
              : ""
          }. Para corrigir depois, ${
            canCancel ? "cancele a aplicação" : "peça a quem pode cancelar a aplicação"
          } e registre outra.`}
          {estimate !== null ? (
            <>
              {" Custo estimado: "}
              <Money value={estimate} />.
            </>
          ) : null}
        </AlertDescription>
      </Alert>
      <p role="status" className="sr-only">
        {announcement}
      </p>
    </div>
  );
}

function PickerStates() {
  const canReadHarvests = useCan("harvest:read");
  const canCreateHarvest = useCan("harvest:create");
  const harvests = useQuery({
    ...harvestListQueryOptions({ per_page: HARVEST_PAGE_SIZE }),
    enabled: canReadHarvests,
  });
  if (!harvests.isSuccess || harvests.data.data.length > 0) return null;
  return (
    <p className="flex flex-wrap items-center gap-x-2 text-sm text-muted-foreground">
      {APPLICATION_FORM_TEXTS.noHarvest}
      {canCreateHarvest ? (
        <TextLink href={NEW_HARVEST_PATH}>
          {APPLICATION_FORM_TEXTS.createHarvest}
        </TextLink>
      ) : null}
    </p>
  );
}

function ApplicationFormBody() {
  const router = useFormRouter();
  const queryClient = useQueryClient();
  const [today] = useState(() => todayInBrasilia());
  const schema = useMemo(() => applicationFormSchema(today), [today]);
  const preset = usePresetPlanting();
  const form = useForm<ApplicationFormInput, unknown, ApplicationFormValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: defaultsOf(today, preset.planting),
  });
  const stepsKey = useFillFromPlanting(
    form,
    preset,
    (arrived) => defaultsOf(today, arrived),
    (typed, filled) => ({
      ...typed,
      harvest: filled.harvest,
      planting: filled.planting,
      plantedArea: filled.plantedArea,
      appliedArea: typed.areaTyped ? typed.appliedArea : filled.appliedArea,
    }),
  );
  const register = useRegisterApplication();
  const { companyId, renew: renewKey } = useRegisterKey(REGISTER_APPLICATION_PATH);
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const cleared = useRef("");
  const [, setEtapa] = useQueryState(
    "etapa",
    parseAsInteger.withOptions({ history: "push", scroll: false }),
  );
  const [detailsOpen, setDetailsOpen] = useState(false);
  const [missing, setMissing] = useState<{ message: string; refresh: boolean } | null>(null);
  const [status, setStatus] = useState("");
  const productNames = useRef(new Map<string, string>());
  const [addingTo, setAddingTo] = useState<Harvest | null>(null);
  const canReadApplications = useCan("field_application:read");
  const leavePath = canReadApplications ? FARMING_PATHS.applications : "/";
  const canReadHarvests = useCan("harvest:read");
  const canReadFields = useCan("field:read");
  const canReadProducts = useCan("product:read");
  const harvests = useQuery({
    ...harvestListQueryOptions({ per_page: HARVEST_PAGE_SIZE }),
    enabled: canReadHarvests,
  });
  const machines = useMachines({ active: true, per_page: 100 }, canReadFields);
  const activeMachines = machines.data?.data ?? [];
  const blockers = [
    ...(canReadHarvests ? [] : [HARVESTS_NO_PERMISSION]),
    ...(canReadFields ? [] : [PLANTINGS_NO_PERMISSION]),
    ...(canReadProducts ? [] : [PRODUCTS_NO_PERMISSION]),
    ...(harvests.isSuccess && harvests.data.data.length === 0
      ? [APPLICATION_FORM_TEXTS.noHarvest]
      : []),
  ];
  const { errors } = useFormState({ control: form.control });
  const values = useWatch({ control: form.control });
  const plantingId = values.planting ?? null;
  const chosenPlanting = useQuery({
    ...plantingQueryOptions(plantingId ?? ""),
    enabled: canReadFields && plantingId !== null,
  });
  const planting = plantingId === null ? null : (chosenPlanting.data ?? null);
  const keepPlanting = (chosen: Planting) =>
    queryClient.setQueryData(plantingQueryOptions(chosen.id).queryKey, chosen);
  const detailsDiffer =
    Boolean(values.endedOn) ||
    values.areaTyped === true ||
    values.operation !== "none" ||
    values.machine !== "none" ||
    values.areaPerPump !== null ||
    Boolean(values.notes);
  const detailsHaveErrors = Boolean(
    errors.endedOn ??
    errors.appliedArea ??
    errors.operation ??
    errors.machine ??
    errors.areaPerPump ??
    errors.notes,
  );
  const open = detailsOpen || detailsDiffer || detailsHaveErrors;

  const refreshPickers = () => {
    setMissing(null);
    void Promise.all([
      queryClient.invalidateQueries({ queryKey: plantingKeys.all }),
      queryClient.invalidateQueries({ queryKey: productKeys.all }),
      queryClient.invalidateQueries({ queryKey: harvestKeys.all }),
      queryClient.invalidateQueries({ queryKey: machineKeys.all }),
    ]);
  };

  const placeError = (error: unknown) => {
    if (!isApiError(error)) return;
    if (error.code === "insufficient_stock") {
      const index = insufficientItem(
        error.message,
        form.getValues("items").map((item) => (item.product ? productNames.current.get(item.product) : undefined)),
      );
      if (index >= 0)
        form.setError(
          `items.${index}.quantity`,
          { type: error.code, message: error.message },
          { shouldFocus: true },
        );
      else setMissing({ message: error.message, refresh: false });
    }
    if (error.status === 404 && error.code === "not_found" && !error.field)
      setMissing({ message: error.message, refresh: true });
  };

  const onSubmit = async (
    valid: ApplicationFormValues,
    context: StepSubmitContext,
  ) => {
    setMissing(null);
    let id: string;
    let alreadySaved: boolean;
    try {
      const saved = await register.mutateAsync({ ...valid, answerLost: answerLost.current });
      id = saved.application.id;
      alreadySaved = saved.alreadySaved;
    } catch (error) {
      if (isFirstAnswerLost(error)) answerLost.current = true;
      placeError(error);
      if (outcome.refusedAfterLeaving(error)) throw new ApiError({ status: 422, code: RENEWED_CODE, message: "" });
      throw error;
    }
    answerLost.current = false;
    outcome.saved(alreadySaved, APPLICATION_FORM_TEXTS.done);
    const activeCompanyId = getActiveCompanyId();
    if (activeCompanyId && activeCompanyId !== companyId) {
      router.push(leavePath);
      return;
    }
    if (!context.another) {
      router.push(canReadApplications ? applicationPath(id) : leavePath);
      return;
    }
    cleared.current = APPLICATION_FORM_TEXTS.anotherAnnouncement.replace(
      APPLICATION_FORM_TEXTS.done,
      alreadySaved ? ALREADY_SAVED_MESSAGE : APPLICATION_FORM_TEXTS.done,
    );
    const current = form.getValues();
    form.reset({
      ...current,
      planting: null,
      plantedArea: null,
      appliedArea: null,
      areaTyped: false,
      notes: "",
      items: current.items.map((item) => ({
        ...item,
        quantity: null,
        quantityTyped: false,
      })),
    });
    window.setTimeout(() => form.setFocus("planting"), 0);
  };

  const steps: StepDefinition<ApplicationFormInput>[] = [
    {
      id: "talhao",
      title: APPLICATION_FORM_TEXTS.stepPlace,
      fields: [
        "harvest",
        "planting",
        "startedOn",
        "endedOn",
        "appliedArea",
        "operation",
        "machine",
        "areaPerPump",
        "notes",
      ],
      render: () => (
        <>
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
                pickDefault={(harvests) =>
                  pickHarvestInProgress(harvests, today)
                }
                onChange={(next) => {
                  if (
                    next !== field.value &&
                    form.getValues("planting") !== null
                  ) {
                    form.setValue("planting", null);
                    form.setValue("plantedArea", null);
                    if (!form.getValues("areaTyped"))
                      form.setValue("appliedArea", null);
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
            render={({ field, controlProps }) => preset.firstLoad ? (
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
                onChange={(next, chosen) => {
                  form.setValue(
                    "plantedArea",
                    chosen?.planted_area_m2 ?? null,
                  );
                  if (!form.getValues("areaTyped")) {
                    form.setValue(
                      "appliedArea",
                      chosen?.planted_area_m2 ?? null,
                    );
                  }
                  if (chosen) keepPlanting(chosen);
                  field.onChange(next);
                }}
                onBlur={field.onBlur}
              />
            )}
          />
          <PickerStates />
          <FormField
            control={form.control}
            name="startedOn"
            label="Início"
            description={APPLICATION_FORM_TEXTS.startHelp}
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
          <Collapsible open={open} onOpenChange={setDetailsOpen}>
            <CollapsibleTrigger asChild>
              <Button
                type="button"
                variant="ghost"
                className="h-auto w-full justify-start px-0 py-2 text-left whitespace-normal max-md:min-h-11"
              >
                <ChevronRight
                  aria-hidden="true"
                  className={
                    open
                      ? "rotate-90 transition-transform"
                      : "transition-transform"
                  }
                />
                <span className="flex min-w-0 flex-col items-start">
                  <span>{APPLICATION_FORM_TEXTS.details}</span>
                  {open ? null : (
                    <span className="text-sm font-normal text-muted-foreground">
                      {APPLICATION_FORM_TEXTS.detailsSummary}
                    </span>
                  )}
                </span>
              </Button>
            </CollapsibleTrigger>
            <CollapsibleContent className="flex flex-col gap-4 pt-2">
              <FormField
                control={form.control}
                name="endedOn"
                label="Fim"
                optional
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
              <FormField
                control={form.control}
                name="appliedArea"
                label="Área aplicada"
                description={APPLICATION_FORM_TEXTS.areaHelp}
                render={({ field, controlProps }) => (
                  <AreaInput
                    {...controlProps}
                    ref={field.ref}
                    name={field.name}
                    value={field.value}
                    onChange={(next) => {
                      form.setValue("areaTyped", true);
                      field.onChange(next);
                    }}
                    onBlur={field.onBlur}
                  />
                )}
              />
              <FormField
                control={form.control}
                name="operation"
                label="Operação"
                optional
                render={({ field, controlProps }) => (
                  <Select value={field.value} onValueChange={field.onChange}>
                    <SelectTrigger
                      {...controlProps}
                      ref={field.ref}
                      className="w-full max-md:h-11"
                    >
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="none">
                        {APPLICATION_FORM_TEXTS.noOperation}
                      </SelectItem>
                      {OPERATIONS.map((operation) => (
                        <SelectItem key={operation} value={operation}>
                          {OPERATION_LABELS[operation]}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                )}
              />
              {activeMachines.length > 0 ? (
                <FormField
                  control={form.control}
                  name="machine"
                  label="Máquina"
                  optional
                  description={APPLICATION_FORM_TEXTS.machineHelp}
                  render={({ field, controlProps }) => (
                    <Select value={field.value} onValueChange={field.onChange}>
                      <SelectTrigger
                        {...controlProps}
                        ref={field.ref}
                        className="w-full max-md:h-11"
                      >
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent>
                        <SelectItem value="none">
                          {APPLICATION_FORM_TEXTS.noOperation}
                        </SelectItem>
                        {activeMachines.map((machine) => (
                          <SelectItem key={machine.id} value={machine.id}>
                            {machine.name}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                  )}
                />
              ) : null}
              <FormField
                control={form.control}
                name="areaPerPump"
                label="Área por bomba"
                optional
                description={APPLICATION_FORM_TEXTS.pumpHelp}
                render={({ field, controlProps }) => (
                  <AreaInput
                    {...controlProps}
                    ref={field.ref}
                    name={field.name}
                    defaultUnit="alqueire_paulista"
                    value={field.value}
                    onChange={field.onChange}
                    onBlur={field.onBlur}
                  />
                )}
              />
              <FormField
                control={form.control}
                name="notes"
                label="Observações"
                optional
                render={({ field, controlProps }) => (
                  <Textarea {...controlProps} {...field} rows={2} />
                )}
              />
            </CollapsibleContent>
          </Collapsible>
          <p role="status" className="sr-only">
            {status}
          </p>
        </>
      ),
    },
    {
      id: "produtos",
      title: APPLICATION_FORM_TEXTS.stepProducts,
      fields: ["doseAreaUnit", "items"],
      render: () => (
        <>
          <EarlierRecordActions
            href={canReadApplications ? FARMING_PATHS.applications : undefined}
            label="Ver aplicações"
            onRegisterAsNew={() => {
              renewKey();
              answerLost.current = false;
            }}
          />
          <ItemsField
            form={form}
            missing={missing}
            onRefresh={refreshPickers}
            planting={planting}
            productNames={productNames}
            onChangeArea={() => {
              setDetailsOpen(true);
              void setEtapa(1);
              window.setTimeout(() => form.setFocus("appliedArea"), 100);
            }}
          />
          <PlantingExpensesWarning plantingId={plantingId} />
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
      {preset.failure ? <ErrorAlert message={preset.failure} onRetry={preset.retry} className="mb-4" /> : null}
      <StepForm
        key={stepsKey}
        form={form}
        steps={steps}
        mode="steps"
        formId="aplicacao"
        draftVersion={1}
        submitLabel={APPLICATION_FORM_TEXTS.submit}
        pendingLabel={APPLICATION_FORM_TEXTS.pending}
        onSubmit={onSubmit}
        onCancel={() => router.push(leavePath)}
        apiErrors={API_ERRORS}
        another={{
          label: APPLICATION_FORM_TEXTS.another,
          pendingLabel: APPLICATION_FORM_TEXTS.pending,
          announcement: () => cleared.current,
        }}
        hasPreset={!preset.absent}
        submitDisabled={blockers.length > 0 || (preset.loading && plantingId === null)}
      />
      <PlantingDialog
        mode={addingTo ? { kind: "from-harvest", harvest: addingTo } : null}
        onClose={() => setAddingTo(null)}
        onSaved={(planting) => {
          if (!planting) return;
          form.setValue("planting", planting.id, { shouldValidate: true });
          form.setValue("plantedArea", planting.planted_area_m2);
          if (!form.getValues("areaTyped"))
            form.setValue("appliedArea", planting.planted_area_m2);
          keepPlanting(planting);
        }}
      />
    </>
  );
}

function ApplicationFormLoader() {
  const canReadApplications = useCan("field_application:read");
  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader
        title={APPLICATION_FORM_TEXTS.title}
        breadcrumb={
          <PageBreadcrumb
            trail={[
              {
                label: APPLICATION_FORM_TEXTS.list,
                href: canReadApplications ? FARMING_PATHS.applications : undefined,
              },
            ]}
            current={APPLICATION_FORM_TEXTS.title}
          />
        }
      />
      <ApplicationFormBody />
    </div>
  );
}

export function ApplicationFormPage() {
  const canCreate = useCan("field_application:create");
  const companyId = useActiveCompany()?.company.id;
  return canCreate ? <ApplicationFormLoader key={companyId} /> : <ForbiddenState />;
}
