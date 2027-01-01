"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { ChevronDown, CircleAlert, Info, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { createParser, parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useEffect, useId, useLayoutEffect, useRef, useState, type Ref } from "react";
import { useForm, useFormState, useWatch, type UseFormReturn } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { DUE_DATE_TEXTS, useDueDate } from "@/components/shared/due-date";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { FormField } from "@/components/shared/form-field";
import { HARVESTS_NO_PERMISSION, HarvestSelect } from "@/components/shared/harvest-select";
import { MoneyInput } from "@/components/shared/money-input";
import {
  NEGATIVE_BALANCE_UNCONFIRMED,
  isNegativeBalanceUnconfirmed,
  useNegativeBalanceConfirm,
} from "@/components/shared/negative-balance-confirm";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PARTNERS_NO_PERMISSION, PartnerCombobox } from "@/components/shared/partner-combobox";
import { PRODUCTS_NO_PERMISSION, ProductCombobox } from "@/components/shared/product-combobox";
import { QuantityInput } from "@/components/shared/quantity-input";
import {
  StepForm,
  type StepDefinition,
  type StepSubmitContext,
} from "@/components/shared/step-form";
import { TimeInput } from "@/components/shared/time-input";
import { WarningNote } from "@/components/shared/warning-note";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { useActiveCompany, useCan, useCanAll, useCanAny, useIsOwner } from "@/lib/account/active-company-context";
import { accountKeys } from "@/lib/account/keys";
import { meQueryOptions } from "@/lib/account/queries";
import { getActiveCompanyId } from "@/lib/active-company";
import { ApiError, isApiError } from "@/lib/api/api-error";
import {
  ALREADY_SAVED_MESSAGE,
  REGISTER_KEY_ERRORS,
  RENEWED_CODE,
  isFirstAnswerLost,
  isLostAnswer,
  mayHaveBeenSaved,
  useRegisterKey,
} from "@/lib/api/register-key";
import { draftKey, readDraft } from "@/lib/drafts";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatMoney, formatTime } from "@/lib/formatters";
import { todayInBrasilia } from "@/lib/period";
import { EVERY_MOVEMENT_CREATE, REGISTER_APPLICATION, REGISTER_MOVEMENT } from "@/lib/permissions";
import { fetchHarvest, harvestKeys, harvestText } from "@/lib/records/harvests";
import { fetchPartner, partnerKeys, partnerQueryOptions } from "@/lib/records/partners";
import { fetchProduct, productKeys } from "@/lib/records/products";
import { stockBalanceKeys, type StockBalance } from "@/lib/records/stock-balances";
import {
  costPerUnit,
  formatQuantity,
  PRODUCT_UNIT_SYMBOLS,
  isProductUnit,
  parseQuantity,
  productUnitSymbol,
  type QuantityUnit,
} from "@/lib/units";
import { useFormRouter } from "@/lib/use-form-router";
import { useRegisterOutcome } from "@/lib/use-register-outcome";
import { cn } from "@/lib/utils";
import { isCalendarDate } from "@/lib/validators";

import { useWithdrawalMarkup } from "../api/finance";
import { useBoardPriceAt } from "../api/grain-debts";
import { REGISTER_MOVEMENT_PATH, useRegisterMovement } from "../api/movements";
import { balanceIn, useOwnerBalances } from "../api/stock-balances";
import { NEW_APPLICATION_PATH, usedByApplication } from "../lib/application-only";
import { COMPANY_STOCK_LABEL, WITHOUT_HARVEST_LABEL } from "../lib/labels";
import { errorBalanceOf } from "../lib/error-balance";
import { balanceLeftText } from "../lib/manual-reversal";
import { isNotFound } from "../lib/page-errors";
import { estimatedCost } from "../lib/stock-math";
import { COMPANY_OWNER, WITHOUT_HARVEST, harvestIdOf, ownerIdOf } from "../lib/stock-params";
import { useFocusAfterSubmit } from "@/lib/use-focus-after-submit";
import {
  DIRECTIONS,
  MANUAL_KINDS,
  asksSalePrice,
  movementBody,
  movementFormSchema,
  needsReason,
  takesCost,
  takesOut,
  TRANSFER_TYPES,
  type ManualKind,
  type MovementFormInput,
  type MovementFormValues,
  type TransferType,
} from "../schemas/movement-schema";
import {
  useDestinationProductMatch,
  useHarvestInProgress,
  useSameOwnerCompanies,
  useStockContext,
} from "./movement-form-data";
import { MOVEMENT_KIND_ICONS } from "./movement-kind-badge";
import { exitBalanceText, negativeConfirmContent, negativeWarningText } from "./negative-confirm-content";
import { RadioField } from "@/components/shared/radio-field";
import { LINK_CLASS } from "@/components/shared/text-link";

const LIST_PATH = "/estoque/movimentos";
const TRAIL = [{ label: "Movimentos", href: LIST_PATH }] as const;
const TITLE = "Registrar movimento";
const SUGGESTED = "Sugerida";
const NO_HARVEST_COVERS = "Nenhuma safra sozinha cobre essa quantidade. Escolha de qual safra sai.";
const FORM_ID = "movimento";
const DRAFT_VERSION = 1;
const PENDING_LABEL = "Registrando…";
const ANOTHER_LABEL = "Registrar e adicionar outro";
const SAVED_BELOW_ZERO = "Movimento registrado.";

export const MOVEMENT_STEPS = {
  kind: "Tipo",
  product: "Produto e quantidade",
  destination: "Para onde",
} as const;

const PRODUCT_FIELDS = [
  "product",
  "owner",
  "harvest",
  "quantity",
  "cost",
  "usedInHarvest",
  "reason",
  "counterparty",
  "whenChanged",
  "date",
  "time",
] as const;

const DESTINATION_FIELDS = [
  "destinationOwner",
  "destinationHarvest",
  "destinationCompany",
  "destinationProduct",
  "salePrice",
  "reason",
  "whenChanged",
  "date",
  "time",
] as const;

const KIND_TEXT: Record<
  ManualKind,
  { label: string; explain: string; submit: string; done: string; noun: string }
> = {
  entry: {
    label: "Entrada",
    explain: "Coloca no estoque. Use para o saldo inicial, por exemplo.",
    submit: "Registrar entrada",
    done: "Entrada registrada.",
    noun: "entrada",
  },
  exit: {
    label: "Saída",
    explain: "Tira do estoque: venda, uso na lavoura ou outra retirada.",
    submit: "Registrar saída",
    done: "Saída registrada.",
    noun: "saída",
  },
  transfer: {
    label: "Transferência",
    explain: "Muda o dono ou a safra do estoque, ou leva para outra companhia sua.",
    submit: "Registrar transferência",
    done: "Transferência registrada.",
    noun: "transferência",
  },
  adjustment: {
    label: "Ajuste",
    explain: "Acerta o saldo depois de uma contagem. Precisa de um motivo.",
    submit: "Registrar ajuste",
    done: "Ajuste registrado.",
    noun: "ajuste",
  },
  loss: {
    label: "Perda",
    explain: "Tira do estoque o que se perdeu. Precisa de um motivo.",
    submit: "Registrar perda",
    done: "Perda registrada.",
    noun: "perda",
  },
};

const TRANSFER_TEXT: Record<TransferType, string> = {
  correction: "Correção de dono ou safra",
  free: "Transferência sem cobrança",
  sale: "Venda",
  company: "Para outra companhia",
};

const TRANSFER_EXPLAIN: Partial<Record<TransferType, string>> = {
  correction:
    "Muda o estoque de dono ou de safra dentro da companhia, por exemplo para consertar um lançamento errado. Entre um parceiro e o estoque da companhia, só o dono corrige, e com motivo.",
  free: "Passa o estoque de um parceiro para outro. Não cria venda nem conta no financeiro.",
};

const ENTRY_EXIT_KINDS: readonly ManualKind[] = ["entry", "exit", "transfer"];
const ENTRY_EXIT_TRANSFERS: readonly TransferType[] = ["sale", "company"];

const DIRECTION_TEXT = { increase: "Aumentar o saldo", decrease: "Diminuir o saldo" } as const;

const NO_OTHER_COMPANY = "Você não tem outra companhia do mesmo dono.";
const REASON_SHOWN = "Campo do motivo mostrado";
const COST_HELP =
  "O valor de toda a quantidade, não o preço de uma unidade. Pode ser R$ 0,00 no saldo inicial.";
const FINANCE_SETTINGS_PATH = "/financeiro/configuracoes";
const APPLICATION_ONLY_TEXT =
  "Defensivo e fertilizante só saem do estoque pela aplicação no talhão. Em venda ou devolução ao fornecedor, informe o comprador em “Mais detalhes”.";

const PARTNER_DEBT_OWNER_ONLY =
  "Só o dono pode lançar entrada em saldo negativo de parceiro. Use Cobrar, Abater com o saldo ou Não cobrar.";
const NO_LONGER_NEGATIVE = "O saldo de quem recebe já não está negativo. Confira antes de registrar.";

function salePriceSentence(markup: number): string {
  return `O financeiro cobra a última lousa lançada mais ${formatMoney(markup)} por saca. Se não houver nenhuma lousa, a venda fica sem preço até alguém que pode editar vendas informar.`;
}

const NO_BOARD_PRICE = "Não há lousa lançada para este produto. Informe o preço.";
const FARM_SALE_PRICE = "A venda fica sem preço até alguém que pode editar vendas informar.";

function referencePriceSentence(reference: number, markup: number): string {
  return `Última lousa mais ${formatMoney(markup)}: ${formatMoney(reference)} por saca.`;
}

function otherPriceSentence(price: number, reference: number): string {
  return `Preço ${price > reference ? "acima" : "abaixo"} da lousa mais o acréscimo. Fica registrado com os dois preços.`;
}

type FormApi = UseFormReturn<MovementFormInput, unknown, MovementFormValues>;

const urlParsers = {
  tipo: parseAsStringLiteral(MANUAL_KINDS),
  produto: parseAsString,
  dono: parseAsString,
  safra: parseAsString,
  usada_na_safra: parseAsString,
  destino: parseAsString,
  quantidade: createParser<number>({
    parse: (text) => {
      const typed = parseQuantity(text, "g");
      return typed.status === "ok" ? typed.value : null;
    },
    serialize: String,
  }),
};

function apiErrors(transferType: TransferType | null): ApiErrorOptions<MovementFormInput> {
  const sale = transferType === "sale";
  return {
    fields: {
      "lines.0.quantity": "quantity",
      "lines.1.quantity": "quantity",
      "lines.0.cost": "cost",
      "lines.1.cost": "cost",
      "lines.0.product_id": "product",
      "lines.1.product_id": transferType === "company" ? "destinationProduct" : "product",
      ...(sale ? {} : { "lines.0.owner_id": "owner" }),
      "lines.1.owner_id": "destinationOwner",
      "lines.0.harvest_id": "harvest",
      "lines.1.harvest_id": sale || transferType === "free" ? "harvest" : "destinationHarvest",
      "lines.1.company_id": "destinationCompany",
      transfer_purpose: "transferType",
      occurred_at: "date",
      price_per_sack: "salePrice",
      counterparty_id: "counterparty",
      used_in_harvest_id: "usedInHarvest",
    },
    codes: {
      insufficient_stock: "quantity",
      [NEGATIVE_BALANCE_UNCONFIRMED]: "none",
      companies_not_same_owner: "destinationCompany",
      application_required: "alert",
      harvest_closing_in_force: "alert",
      not_found: "none",
      forbidden: "alert",
      ...REGISTER_KEY_ERRORS,
    },
  };
}

type Preset = Record<"produto" | "dono" | "safra" | "usada_na_safra" | "destino", string | null> & {
  tipo: ManualKind | null;
  quantidade: number | null;
};

function defaultsFrom(
  url: Preset,
  now: Date,
  pricesSale: boolean,
  kinds: readonly ManualKind[],
): MovementFormInput {
  return {
    kind: url.tipo && kinds.includes(url.tipo) ? url.tipo : null,
    transferType: null,
    direction: null,
    product: url.produto,
    productCategory: null,
    owner: url.dono ?? (url.destino ? "" : COMPANY_OWNER),
    harvest: url.destino ? null : url.safra,
    quantity: url.quantidade,
    cost: null,
    pricesSale,
    salePrice: null,
    usedInHarvest: url.usada_na_safra,
    destinationCompany: null,
    destinationProduct: null,
    destinationOwner: COMPANY_OWNER,
    destinationHarvest: null,
    reason: "",
    counterparty: null,
    date: todayInBrasilia(now),
    time: formatTime(now.toISOString()),
    whenChanged: false,
  };
}

function quantityValue(value: unknown): number | null {
  return typeof value === "number" ? value : null;
}

function BlockingNotice({ id, messages }: { id: string; messages: string[] }) {
  if (messages.length === 0) return null;
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription id={id}>
        {messages.map((message) => (
          <p key={message}>{message}</p>
        ))}
      </AlertDescription>
    </Alert>
  );
}

function MissingAlert({
  message,
  onRefresh,
  alertRef,
}: {
  message: string;
  onRefresh: () => void;
  alertRef: Ref<HTMLDivElement>;
}) {
  return (
    <Alert ref={alertRef} variant="destructive" role="alert" tabIndex={-1}>
      <CircleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{message}</p>
        <Button type="button" variant="outline" className="text-foreground" onClick={onRefresh}>
          Atualizar listas
        </Button>
      </AlertDescription>
    </Alert>
  );
}

function OwnerPicker({
  form,
  name,
  label,
  optional = false,
  partnersOnly = false,
  companyId,
  onPicked,
}: {
  form: FormApi;
  name: "owner" | "destinationOwner";
  label: string;
  optional?: boolean;
  partnersOnly?: boolean;
  companyId?: string;
  onPicked?: () => void;
}) {
  return (
    <FormField
      control={form.control}
      name={name}
      label={label}
      optional={optional}
      render={({ field, controlProps }) => (
        <PartnerCombobox
          {...controlProps}
          ref={field.ref}
          value={partnersOnly && field.value === COMPANY_OWNER ? null : field.value || null}
          onChange={(next) => {
            field.onChange(next ?? (optional ? COMPANY_OWNER : ""));
            onPicked?.();
          }}
          onBlur={field.onBlur}
          leadingOptions={
            partnersOnly ? undefined : [{ value: COMPANY_OWNER, label: COMPANY_STOCK_LABEL }]
          }
          companyId={companyId}
          clearLabel={optional ? `Limpar ${label.toLocaleLowerCase("pt-BR")}` : undefined}
        />
      )}
    />
  );
}

function SalePriceLine({ markup }: { markup: number }) {
  return (
    <>
      {salePriceSentence(markup)}{" "}
      <Link href={FINANCE_SETTINGS_PATH} target="_blank" rel="noopener" className={LINK_CLASS}>
        Ver as configurações <span className="sr-only">(abre em outra aba)</span>
      </Link>
    </>
  );
}

function BuyerPicker({
  form,
  markup,
  priceNote,
}: {
  form: FormApi;
  markup: ReturnType<typeof useWithdrawalMarkup> | null;
  priceNote?: string;
}) {
  const priceLine = markup === null ? priceNote : markup.isPending ? (
    <span data-slot="skeleton" className="block h-4 w-48 max-w-full animate-pulse rounded-md bg-muted" />
  ) : markup.isSuccess ? (
    <SalePriceLine markup={markup.data} />
  ) : undefined;
  return (
    <FormField
      control={form.control}
      name="destinationOwner"
      label="Dono"
      note={priceLine}
      render={({ field, controlProps }) => (
        <PartnerCombobox
          {...controlProps}
          ref={field.ref}
          value={field.value === COMPANY_OWNER ? null : field.value}
          onChange={(next) => field.onChange(next)}
          onBlur={field.onBlur}
        />
      )}
    />
  );
}

function SalePriceField({
  form,
  loading,
  reference,
  markup,
  noBoardPrice,
  soldOn,
}: {
  form: FormApi;
  loading: boolean;
  reference: number | null;
  markup: number | undefined;
  noBoardPrice: boolean;
  soldOn: string;
}) {
  const price = quantityValue(useWatch({ control: form.control, name: "salePrice" }));
  const due = useDueDate({ word: "receber", date: soldOn });
  const hint = loading ? (
    <span data-slot="skeleton" className="block h-4 w-48 max-w-full animate-pulse rounded-md bg-muted" />
  ) : reference !== null && markup !== undefined ? (
    referencePriceSentence(reference, markup)
  ) : noBoardPrice ? (
    NO_BOARD_PRICE
  ) : undefined;
  return (
    <FormField
      control={form.control}
      name="salePrice"
      label="Preço por saca"
      description={hint}
      note={
        <span aria-live="polite" className="flex flex-col items-start gap-2">
          {reference !== null && price !== null && price > 0 && price !== reference ? (
            <span className="flex items-center gap-1.5">
              <TriangleAlert aria-hidden="true" className="size-4 shrink-0 text-warning" />
              {otherPriceSentence(price, reference)}
            </span>
          ) : null}{" "}
          {due.failed ? null : <span className="tabular-nums">{due.sentence}</span>}{" "}
          {due.past ? <WarningNote>{DUE_DATE_TEXTS.past}</WarningNote> : null}
        </span>
      }
      render={({ field, controlProps }) => (
        <MoneyInput
          {...controlProps}
          ref={field.ref}
          name={field.name}
          value={field.value}
          onChange={field.onChange}
          onBlur={field.onBlur}
          suffix="por saca"
        />
      )}
    />
  );
}

function HarvestPicker({
  form,
  name,
  label = "Safra",
  crop,
  companyId,
  suggested,
  hint,
  note,
  onPicked,
}: {
  form: FormApi;
  name: "harvest" | "destinationHarvest";
  label?: string;
  crop: string | null;
  companyId?: string;
  suggested: boolean;
  hint?: string;
  note?: (value: string) => string | null;
  onPicked: () => void;
}) {
  return (
    <FormField
      control={form.control}
      name={name}
      label={label}
      description={suggested ? SUGGESTED : hint}
      render={({ field, controlProps }) => (
        <HarvestSelect
          {...controlProps}
          ref={field.ref}
          value={field.value}
          onChange={(next) => {
            field.onChange(next);
            onPicked();
          }}
          onChooseAgain={onPicked}
          onBlur={field.onBlur}
          crop={crop}
          companyId={companyId}
          trailingOptions={[{ value: WITHOUT_HARVEST, label: WITHOUT_HARVEST_LABEL }]}
          optionNote={note}
        />
      )}
    />
  );
}

function namedOwner(balances: readonly StockBalance[] | undefined): string | null {
  return balances?.find((balance) => balance.owner_name)?.owner_name ?? null;
}

function MovementForm() {
  const router = useFormRouter();
  const queryClient = useQueryClient();
  const [url] = useQueryStates(urlParsers);
  const canPriceSale = useCan("sale:update");
  const canEveryMovement = useCan(EVERY_MOVEMENT_CREATE);
  const isOwner = useIsOwner();
  const kinds: readonly ManualKind[] = canEveryMovement ? MANUAL_KINDS : ENTRY_EXIT_KINDS;
  const transferTypes: readonly TransferType[] = canEveryMovement ? TRANSFER_TYPES : ENTRY_EXIT_TRANSFERS;
  const [initial] = useState(() => defaultsFrom(url, new Date(), canPriceSale, kinds));
  const [hasPreset] = useState(() => Object.values(url).some((value) => value !== null));
  const [covered, setCovered] = useState(() =>
    url.destino ? { owner: url.destino, harvest: url.safra, quantity: url.quantidade } : null,
  );
  const register = useRegisterMovement();
  const { renew: renewKey } = useRegisterKey(REGISTER_MOVEMENT_PATH);
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const confirmed = useRef<string | null>(null);
  const cleared = useRef("");
  const canReadMovements = useCan("movement:read");
  const leavePath = canReadMovements ? LIST_PATH : "/";
  const canReadProducts = useCan("product:read");
  const canReadHarvests = useCan("harvest:read");
  const canReadPartners = useCan("partner:read");
  const userId = useQuery({ ...meQueryOptions(), enabled: false }).data?.id ?? null;
  const companyId = useActiveCompany()?.company.id ?? null;
  const companyKind = useActiveCompany()?.company.kind;
  const canApply = useCanAll(REGISTER_APPLICATION);
  const [restoringDraft] = useState(
    () =>
      !hasPreset &&
      userId !== null &&
      companyId !== null &&
      readDraft(draftKey(userId, companyId, FORM_ID), DRAFT_VERSION) !== null,
  );
  const form = useForm<MovementFormInput, unknown, MovementFormValues>({
    resolver: zodResolver(movementFormSchema),
    mode: "onTouched",
    defaultValues: initial,
    shouldUnregister: false,
  });
  const focusLater = useFocusAfterSubmit(form.control);
  const negativeBalance = useNegativeBalanceConfirm({
    onBack: () => focusLater(() => form.setFocus("quantity")),
  });
  const blockingId = useId();
  const missingRef = useRef<HTMLDivElement>(null);
  const suggestedHarvest = useRef<string | null>(null);
  const suggestedDestinationHarvest = useRef<string | null>(null);
  const matchedDestinationProduct = useRef<string | null>(null);
  const suggestedPrice = useRef<number | null>(null);
  const [openedAt, setOpenedAt] = useState(() => new Date().toISOString());
  const [missing, setMissing] = useState<string | null>(null);
  const [announcement, setAnnouncement] = useState("");
  const [harvestManual, setHarvestManual] = useState(initial.harvest !== null);
  const [destinationHarvestManual, setDestinationHarvestManual] = useState(false);
  const [usedInTouched, setUsedInTouched] = useState(
    initial.usedInHarvest !== null || restoringDraft,
  );
  const [destinationProductTouched, setDestinationProductTouched] = useState(false);
  const [quantityUnit, setQuantityUnit] = useState<QuantityUnit>("kg");
  const [detailsOpen, setDetailsOpen] = useState(false);

  const values = useWatch({ control: form.control });
  const { errors } = useFormState({ control: form.control });
  const kind = values.kind ?? null;
  const transferType = values.transferType ?? null;
  const direction = values.direction ?? null;
  const productId = values.product ?? null;
  const owner = values.owner ?? COMPANY_OWNER;
  const harvest = values.harvest ?? null;
  const quantity = quantityValue(values.quantity ?? null);
  const today = todayInBrasilia();
  const day = values.date && isCalendarDate(values.date) ? values.date : today;
  const sale = kind === "transfer" && transferType === "sale";
  const toCompany = kind === "transfer" && transferType === "company";
  const correction = kind === "transfer" && transferType === "correction";
  const free = kind === "transfer" && transferType === "free";
  const changesOwner = correction || free;
  const reasonRequired = needsReason({
    kind,
    transferType,
    owner,
    destinationOwner: values.destinationOwner ?? null,
  });
  const [wasReasonRequired, setWasReasonRequired] = useState(reasonRequired);
  if (reasonRequired !== wasReasonRequired) {
    setWasReasonRequired(reasonRequired);
    if (!reasonRequired && values.reason?.trim()) setDetailsOpen(true);
  }
  useLayoutEffect(() => {
    if (!reasonRequired) form.clearErrors("reason");
  }, [reasonRequired, form]);

  const stock = useStockContext({
    kind,
    direction,
    transferType,
    productId,
    owner: free && owner === COMPANY_OWNER ? "" : owner,
    harvest,
    quantity,
    day,
  });
  const product = stock.product;
  const grain = stock.grain;
  const productUnit = product && isProductUnit(product.unit) ? product.unit : null;
  const unitSymbol = productUnitSymbol(product?.unit) ?? "kg";
  const shownUnit: QuantityUnit = grain ? quantityUnit : unitSymbol;
  const inProgress = useHarvestInProgress(today, canReadHarvests);
  const otherCompanies = useSameOwnerCompanies();
  const destinationCompany = values.destinationCompany ?? null;
  const destinationMatch = useDestinationProductMatch({
    enabled: toCompany && canReadProducts && !destinationProductTouched,
    companyId: destinationCompany,
    name: product?.name ?? null,
    category: product?.category ?? null,
    subcategory: product?.subcategory ?? null,
    unit: product?.unit ?? null,
  });
  const isFarm = companyKind === "farm";
  const markup = useWithdrawalMarkup({ enabled: sale && !isFarm });
  const canReadBoard = useCan("board_price:read") && !isFarm;
  const pricing = asksSalePrice({
    kind,
    transferType,
    productCategory: product?.category ?? null,
    pricesSale: canPriceSale,
  });
  const board = useBoardPriceAt(productId ?? "", openedAt, {
    enabled: pricing && canReadBoard && productId !== null,
  });
  const loadingReference = pricing && !isFarm && (markup.isPending || (canReadBoard && board.isPending));
  const referencePrice =
    pricing && markup.data !== undefined && board.data ? board.data.price_per_sack + markup.data : null;
  const confirmable = changesOwner || (kind === "adjustment" && direction === "decrease");
  const ownerId = ownerIdOf(owner) || null;
  const destinationOwnerId = changesOwner ? ownerIdOf(values.destinationOwner ?? COMPANY_OWNER) : null;
  const toCovered =
    covered !== null && (changesOwner || sale) && values.destinationOwner === covered.owner;
  const receivingHarvest = correction ? (values.destinationHarvest ?? null) : harvest;
  const destinationBalances = useOwnerBalances(productId, values.destinationOwner ?? null, {
    enabled: (changesOwner || toCovered) && stock.canSeeBalances && product !== undefined,
  });
  const ownerNameInBalances = namedOwner(stock.balances);
  const destinationNameInBalances = namedOwner(destinationBalances.data?.data);
  const ownerPartner = useQuery({
    ...partnerQueryOptions(ownerId ?? ""),
    enabled:
      (confirmable || kind === "exit") && canReadPartners && ownerId !== null && ownerNameInBalances === null,
  });
  const destinationPartner = useQuery({
    ...partnerQueryOptions(destinationOwnerId ?? ""),
    enabled:
      changesOwner &&
      canReadPartners &&
      destinationOwnerId !== null &&
      destinationNameInBalances === null,
  });
  const ownerName = ownerNameInBalances ?? ownerPartner.data?.name ?? null;
  const goesNegative =
    confirmable &&
    ownerId !== null &&
    stock.available !== null &&
    quantity !== null &&
    quantity > stock.available;

  useEffect(() => {
    const category = product?.category ?? null;
    if (form.getValues("productCategory") !== category) form.setValue("productCategory", category);
  }, [product?.category, form]);

  useEffect(() => {
    if (!grain || harvestManual || stock.originSuggestion === undefined) return;
    const current = form.getValues("harvest");
    if (current !== null && current !== suggestedHarvest.current && current !== stock.originSuggestion) {
      return;
    }
    suggestedHarvest.current = stock.originSuggestion;
    if (current !== stock.originSuggestion) form.setValue("harvest", stock.originSuggestion);
  }, [grain, harvestManual, stock.originSuggestion, form]);

  useEffect(() => {
    if (!correction || destinationHarvestManual || stock.destinationSuggestion === undefined) return;
    const current = form.getValues("destinationHarvest");
    if (
      current !== null &&
      current !== suggestedDestinationHarvest.current &&
      current !== stock.destinationSuggestion
    ) {
      return;
    }
    suggestedDestinationHarvest.current = stock.destinationSuggestion;
    if (current !== stock.destinationSuggestion) {
      form.setValue("destinationHarvest", stock.destinationSuggestion);
    }
  }, [correction, destinationHarvestManual, stock.destinationSuggestion, form]);

  useEffect(() => {
    if (usedInTouched || inProgress === null) return;
    if (form.getValues("usedInHarvest") === null) form.setValue("usedInHarvest", inProgress);
  }, [usedInTouched, inProgress, form]);

  useEffect(() => {
    if (!toCompany || destinationProductTouched || destinationMatch === null) return;
    const current = form.getValues("destinationProduct");
    if (current !== null && current !== matchedDestinationProduct.current && current !== destinationMatch) {
      return;
    }
    matchedDestinationProduct.current = destinationMatch;
    if (current !== destinationMatch) form.setValue("destinationProduct", destinationMatch);
  }, [toCompany, destinationProductTouched, destinationMatch, form]);

  useEffect(() => {
    if (!pricing || loadingReference) return;
    const current = form.getValues("salePrice");
    if (current !== null && current !== suggestedPrice.current) return;
    suggestedPrice.current = referencePrice;
    if (current !== referencePrice) form.setValue("salePrice", referencePrice);
  }, [pricing, loadingReference, referencePrice, form]);

  const detailsHaveErrors = Boolean(
    errors.date || errors.time || errors.counterparty || (!reasonRequired && errors.reason),
  );
  const showDetails = detailsOpen || detailsHaveErrors;

  const takesIn = kind === "entry" || (kind === "adjustment" && direction === "increase");
  const receiving = changesOwner
    ? destinationOwnerId && balanceIn(destinationBalances.data?.data, harvestIdOf(receivingHarvest))
    : takesIn && ownerId && balanceIn(stock.balances, harvestIdOf(harvest));
  const coversDebt = !isOwner && Boolean(receiving && receiving.quantity < 0);
  const noLongerNegative =
    toCovered &&
    receivingHarvest === covered?.harvest &&
    destinationBalances.data !== undefined &&
    (balanceIn(destinationBalances.data.data, harvestIdOf(receivingHarvest))?.quantity ?? 0) >= 0 &&
    !register.isPending &&
    !register.isSuccess;

  const blockers = [
    ...(coversDebt ? [PARTNER_DEBT_OWNER_ONLY] : []),
    ...(canReadProducts ? [] : [PRODUCTS_NO_PERMISSION]),
    ...(grain && !canReadHarvests ? [HARVESTS_NO_PERMISSION] : []),
    ...((sale || free) && !canReadPartners ? [PARTNERS_NO_PERMISSION] : []),
  ];

  const fillCoveredQuantity = (receives: boolean) => {
    if (!covered) return;
    const current = form.getValues("quantity");
    if (current !== null && current !== covered.quantity) return;
    form.setValue("quantity", receives ? covered.quantity : null);
  };

  const chooseKind = (next: string) => {
    const chosen = MANUAL_KINDS.find((each) => each === next);
    if (!chosen) return;
    fillCoveredQuantity(false);
    form.setValue("transferType", null);
    form.setValue("direction", null);
    form.setValue("destinationCompany", null);
    form.setValue("destinationProduct", null);
    form.setValue("destinationOwner", COMPANY_OWNER);
    form.setValue("destinationHarvest", null);
    form.clearErrors();
    setAnnouncement(`Campos de ${KIND_TEXT[chosen].noun} mostrados`);
  };

  const chooseTransferType = (next: string) => {
    const oneHarvest = next === "sale" || next === "free";
    const target = next === "correction" || (oneHarvest && covered?.owner !== COMPANY_OWNER) ? covered : null;
    fillCoveredQuantity(target !== null);
    const destinationHarvest = next === "correction" ? (target?.harvest ?? null) : null;
    form.setValue("destinationCompany", null);
    form.setValue("destinationProduct", null);
    form.setValue("destinationOwner", target?.owner ?? (oneHarvest ? null : COMPANY_OWNER));
    form.setValue("destinationHarvest", next === "company" ? WITHOUT_HARVEST : destinationHarvest);
    setDestinationHarvestManual(destinationHarvest !== null);
    if (covered) {
      const bothSides = oneHarvest ? (target?.harvest ?? null) : null;
      form.setValue("harvest", bothSides);
      setHarvestManual(bothSides !== null);
    }
    setDestinationProductTouched(false);
  };

  const chooseProduct = () => {
    fillCoveredQuantity(false);
    if (toCovered) form.setValue("destinationOwner", null);
    if (covered && correction) form.setValue("destinationHarvest", null);
    setCovered(null);
    form.setValue("destinationProduct", null);
    setDestinationProductTouched(false);
    setHarvestManual(false);
    setDestinationHarvestManual(false);
    setQuantityUnit("kg");
    form.setValue("harvest", null);
    suggestedPrice.current = null;
    form.setValue("salePrice", null);
  };

  const refreshLists = async () => {
    await Promise.all([
      queryClient.invalidateQueries({ queryKey: productKeys.all }),
      queryClient.invalidateQueries({ queryKey: partnerKeys.all }),
      queryClient.invalidateQueries({ queryKey: harvestKeys.all }),
      queryClient.invalidateQueries({ queryKey: stockBalanceKeys.all }),
      queryClient.invalidateQueries({ queryKey: accountKeys.companies() }),
    ]);
    const current = form.getValues();
    const destination = current.destinationCompany ?? undefined;
    const exists = async (check: () => Promise<unknown>) => {
      try {
        await check();
        return true;
      } catch (error) {
        return !isNotFound(error);
      }
    };
    const checks: [keyof MovementFormInput, string | null, () => Promise<unknown>, unknown][] = [
      ["product", current.product, () => fetchProduct(current.product ?? ""), null],
      [
        "owner",
        current.owner === COMPANY_OWNER ? null : current.owner,
        () => fetchPartner(current.owner),
        COMPANY_OWNER,
      ],
      ["harvest", harvestIdOf(current.harvest), () => fetchHarvest(current.harvest ?? ""), null],
      [
        "destinationProduct",
        current.destinationProduct,
        () => fetchProduct(current.destinationProduct ?? "", { companyId: destination }),
        null,
      ],
      [
        "destinationOwner",
        current.destinationOwner === COMPANY_OWNER ? null : current.destinationOwner,
        () => fetchPartner(current.destinationOwner ?? "", { companyId: destination }),
        current.transferType === "sale" || current.transferType === "free" ? null : COMPANY_OWNER,
      ],
      [
        "destinationHarvest",
        harvestIdOf(current.destinationHarvest),
        () => fetchHarvest(current.destinationHarvest ?? "", { companyId: destination }),
        null,
      ],
      ["counterparty", current.counterparty, () => fetchPartner(current.counterparty ?? ""), null],
      ["usedInHarvest", current.usedInHarvest, () => fetchHarvest(current.usedInHarvest ?? ""), null],
    ];
    for (const [field, id, check, empty] of checks) {
      if (id && !(await exists(check))) {
        form.setValue(field, empty as never);
        if (field === "harvest") setHarvestManual(false);
      }
    }
    if (
      current.destinationCompany &&
      !otherCompanies.some((company) => company.id === current.destinationCompany)
    ) {
      form.setValue("destinationCompany", null);
    }
    setMissing(null);
  };

  const confirmContentFor = (refusal: unknown, valid: MovementFormValues) => {
    const balance = errorBalanceOf(refusal);
    if (balance === null) return null;
    const known = {
      balance,
      partnerName: ownerName,
      productName: product?.name ?? null,
      grain,
      harvestName:
        stock.harvests?.find((each) => each.id === balance.harvest_id)?.name ??
        balanceIn(stock.balances, balance.harvest_id ?? null)?.harvest_name ??
        null,
      unit: PRODUCT_UNIT_SYMBOLS[balance.unit],
    };
    if (!confirmable && (balance.owner_id ?? null) !== null) return exitBalanceText(known);
    const destinationKnown = destinationBalances.data?.data;
    const destinationQuantity = destinationKnown
      ? (balanceIn(destinationKnown, harvestIdOf(valid.destinationHarvest))?.quantity ?? 0)
      : null;
    const destinationHarvestId = harvestIdOf(valid.destinationHarvest);
    const destinationHarvest = !grain
      ? null
      : destinationHarvestId === null
        ? WITHOUT_HARVEST_LABEL.toLocaleLowerCase("pt-BR")
        : harvestText(
            stock.harvests?.find((each) => each.id === destinationHarvestId)?.name ??
              balanceIn(destinationKnown, destinationHarvestId)?.harvest_name ??
              "de destino",
          );
    const destination = changesOwner
      ? {
          name:
            destinationOwnerId === null
              ? COMPANY_STOCK_LABEL
              : (destinationNameInBalances ??
                destinationPartner.data?.name ??
                "o parceiro de destino"),
          harvest: destinationHarvest,
          resulting:
            destinationQuantity !== null && balance.current != null
              ? destinationQuantity + valid.quantity
              : null,
        }
      : null;
    return negativeConfirmContent({ ...known, quantity: valid.quantity, destination });
  };

  const onSubmit = async (valid: MovementFormValues, context: StepSubmitContext) => {
    if (blockers.length > 0) return;
    setMissing(null);
    const body = movementBody(byApplication ? { ...valid, usedInHarvest: null } : valid);
    const typed = JSON.stringify(body);
    let alreadySaved = false;
    let { done } = KIND_TEXT[valid.kind];
    const save = async (sent: typeof body) => {
      const saved = await register.mutateAsync({ ...sent, answerLost: answerLost.current });
      alreadySaved = saved.alreadySaved;
      const negative = saved.negativeBalances[0];
      if (!negative) return;
      const origin = saved.movement.lines.find((line) => line.quantity < 0) ?? null;
      done = balanceLeftText(SAVED_BELOW_ZERO, negative, origin);
    };
    const saveConfirmed = () => {
      confirmed.current = typed;
      return save({ ...body, confirm_negative_balance: true });
    };
    try {
      if (confirmed.current === typed) await saveConfirmed();
      else {
        await save(body).catch((refusal: unknown) => {
          if (!isNegativeBalanceUnconfirmed(refusal) || outcome.hasLeft()) throw refusal;
          return negativeBalance.ask(refusal, saveConfirmed, confirmContentFor(refusal, valid), grain);
        });
      }
    } catch (error) {
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (!isLostAnswer(error)) confirmed.current = null;
      if (mayHaveBeenSaved(error)) {
        setHarvestManual(true);
        setDestinationHarvestManual(true);
        suggestedPrice.current = null;
      }
      if (isApiError(error) && error.status === 404 && error.code === "not_found" && !error.field) {
        setMissing(error.message);
        focusLater(() => missingRef.current?.focus());
      }
      if (outcome.refusedAfterLeaving(error)) throw new ApiError({ status: 422, code: RENEWED_CODE, message: "" });
      throw error;
    }
    answerLost.current = false;
    confirmed.current = null;
    outcome.saved(alreadySaved, done);
    const activeCompanyId = getActiveCompanyId();
    const companyChanged = Boolean(activeCompanyId) && activeCompanyId !== companyId;
    if (companyChanged || !context.another) {
      router.push(leavePath);
      return;
    }
    cleared.current = `${alreadySaved ? ALREADY_SAVED_MESSAGE : done} Formulário limpo.`;
    form.reset({
      ...defaultsFrom(
        { tipo: valid.kind, produto: null, dono: null, safra: null, usada_na_safra: null, destino: null, quantidade: null },
        new Date(),
        canPriceSale,
        kinds,
      ),
      owner: valid.owner || COMPANY_OWNER,
      usedInHarvest: valid.kind === "exit" || valid.kind === "loss" ? valid.usedInHarvest : null,
    });
    setCovered(null);
    setHarvestManual(false);
    setDestinationHarvestManual(false);
    setDestinationProductTouched(false);
    setDetailsOpen(false);
    setQuantityUnit("kg");
    suggestedPrice.current = null;
    setOpenedAt(new Date().toISOString());
  };

  const availableText =
    stock.available !== null ? formatQuantity(stock.available, shownUnit) : null;
  const showAvailable = takesOut(kind, direction) && stock.available !== null && product !== undefined;
  const loadingAvailable = takesOut(kind, direction) && stock.balancesLoading;
  const estimate =
    !grain && takesOut(kind, direction) ? estimatedCost(stock.originBalance, quantity) : null;
  const perUnit =
    !grain && takesCost(kind, direction) && productUnit
      ? costPerUnit(typeof values.cost === "number" ? values.cost : null, quantity, productUnit)
      : null;
  const harvestNote =
    stock.canSeeBalances && stock.balances && takesOut(kind, direction)
      ? (value: string) =>
          formatQuantity(
            balanceIn(stock.balances, harvestIdOf(value))?.quantity ?? 0,
            grain ? quantityUnit : unitSymbol,
          )
      : undefined;
  const crop = grain ? (product?.subcategory ?? null) : null;
  const kindText = kind ? KIND_TEXT[kind] : null;

  const quantityNote =
    showAvailable || loadingAvailable || estimate !== null ? (
      <span className="flex flex-col gap-1">
        {loadingAvailable ? (
          <span className="flex items-center gap-2">
            Disponível:
            <span data-slot="skeleton" className="block h-4 w-20 animate-pulse rounded-md bg-muted" />
          </span>
        ) : null}
        {showAvailable ? (
          <span className="flex flex-wrap items-center justify-between gap-2">
            <span className="tabular-nums">{`Disponível: ${availableText}`}</span>
            {stock.available !== null && stock.available > 0 ? (
              <Button
                type="button"
                variant="link"
                className="h-auto p-0 max-md:min-h-11"
                onClick={() =>
                  form.setValue("quantity", stock.available, {
                    shouldDirty: true,
                    shouldValidate: true,
                  })
                }
              >
                Usar tudo
              </Button>
            ) : null}
          </span>
        ) : null}
        <span aria-live="polite" className="empty:hidden">
          {showAvailable && goesNegative ? (
            <span className="flex items-center gap-1.5">
              <TriangleAlert aria-hidden="true" className="size-4 shrink-0 text-warning" />
              {negativeWarningText(ownerName)}
            </span>
          ) : null}
        </span>
        {estimate !== null && stock.originBalance?.average_cost != null ? (
          <span aria-live="polite" className="tabular-nums">
            {`Custo estimado: ${formatMoney(estimate)} (custo médio de ${formatMoney(stock.originBalance.average_cost)} por ${unitSymbol})`}
          </span>
        ) : null}
      </span>
    ) : undefined;

  const quantityField = (
    <FormField
      control={form.control}
      name="quantity"
      label="Quantidade"
      note={quantityNote}
      errorHint={(type) =>
        type === "insufficient_stock" && availableText ? `Disponível: ${availableText}.` : null
      }
      render={({ field, controlProps }) => (
        <QuantityInput
          {...controlProps}
          ref={field.ref}
          name={field.name}
          value={field.value}
          onChange={field.onChange}
          onBlur={field.onBlur}
          unit={shownUnit}
          units={grain ? ["kg", "sc"] : undefined}
          onUnitChange={setQuantityUnit}
        />
      )}
    />
  );

  const productField = (
    <FormField
      control={form.control}
      name="product"
      label="Produto"
      render={({ field, controlProps }) => (
        <ProductCombobox
          {...controlProps}
          ref={field.ref}
          value={field.value}
          onChange={(next, record) => {
            if (next && record) queryClient.setQueryData(productKeys.detail(next), record);
            field.onChange(next);
            chooseProduct();
          }}
          onBlur={field.onBlur}
        />
      )}
    />
  );

  const byApplication = usedByApplication(companyKind, kind, product?.category, ownerIdOf(owner) === null);
  const applicationNotice = byApplication && kind === "exit" && !values.counterparty ? (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription>
        {APPLICATION_ONLY_TEXT}
        {canApply ? (
          <>
            {" "}
            <Link href={NEW_APPLICATION_PATH} className={LINK_CLASS}>
              Registrar aplicação
            </Link>
          </>
        ) : null}
      </AlertDescription>
    </Alert>
  ) : null;

  const originHarvest = grain ? (
    <HarvestPicker
      form={form}
      name="harvest"
      crop={crop}
      suggested={!harvestManual && harvest !== null && harvest === stock.originSuggestion}
      hint={harvest === null && stock.originSuggestion === null ? NO_HARVEST_COVERS : undefined}
      note={harvestNote}
      onPicked={() => setHarvestManual(true)}
    />
  ) : null;

  const earlierRecordActions = (
    <EarlierRecordActions
      href={canReadMovements ? LIST_PATH : undefined}
      label="Ver movimentos"
      onRegisterAsNew={() => {
        renewKey();
        answerLost.current = false;
      }}
    />
  );
  const missingAlert = missing ? (
    <MissingAlert message={missing} alertRef={missingRef} onRefresh={() => void refreshLists()} />
  ) : null;
  const blockingNotice = <BlockingNotice id={blockingId} messages={blockers} />;

  const kindFields = (
    <>
      {blockingNotice}
      <RadioField
        control={form.control}
        name="kind"
        legend="Tipo de movimento"
        options={kinds.map((each) => ({
          value: each,
          label: KIND_TEXT[each].label,
          icon: MOVEMENT_KIND_ICONS[each],
        }))}
        description={kindText ? kindText.explain : "Escolha o tipo de movimento para continuar."}
        onValueChange={chooseKind}
        className="grid-cols-2 md:grid-cols-1"
      />
      {kind === "adjustment" ? (
        <RadioField
          control={form.control}
          name="direction"
          legend="Direção"
          options={DIRECTIONS.map((each) => ({ value: each, label: DIRECTION_TEXT[each] }))}
          className="md:grid-cols-2"
        />
      ) : null}
      {kind === "transfer" ? (
        <RadioField
          control={form.control}
          name="transferType"
          legend="Tipo de transferência"
          options={transferTypes.map((each) => ({
            value: each,
            label: TRANSFER_TEXT[each],
            disabled: each === "company" && otherCompanies.length === 0,
          }))}
          description={transferType ? TRANSFER_EXPLAIN[transferType] : undefined}
          note={otherCompanies.length === 0 ? NO_OTHER_COMPANY : undefined}
          onValueChange={chooseTransferType}
          className="md:grid-cols-2"
        />
      ) : null}
    </>
  );

  const originFields = (
    <>
      {blockingNotice}
      {productField}
      <FieldSet className="gap-4">
        <FieldLegend variant="label" className="mb-0 text-base font-semibold">
          De
        </FieldLegend>
        {sale ? (
          <p className="text-sm">{COMPANY_STOCK_LABEL}</p>
        ) : (
          <>
            <OwnerPicker form={form} name="owner" label="Dono" partnersOnly={free} />
            {originHarvest}
          </>
        )}
      </FieldSet>
      {sale ? originHarvest : null}
      {quantityField}
    </>
  );

  const destinationFields = (
    <FieldSet className="gap-4">
      <FieldLegend variant="label" className="mb-0 text-base font-semibold">
        Para
      </FieldLegend>
      {sale ? (
        <BuyerPicker
          form={form}
          markup={pricing || isFarm ? null : markup}
          priceNote={isFarm && !pricing ? FARM_SALE_PRICE : undefined}
        />
      ) : null}
      {free ? <OwnerPicker form={form} name="destinationOwner" label="Dono" partnersOnly /> : null}
      {pricing ? (
        <SalePriceField
          form={form}
          loading={loadingReference}
          reference={referencePrice}
          markup={markup.data}
          noBoardPrice={board.data === null}
          soldOn={day}
        />
      ) : null}
      {correction ? (
        <>
          <OwnerPicker
            form={form}
            name="destinationOwner"
            label="Dono"
            onPicked={() =>
              setAnnouncement(!reasonRequired && needsReason(form.getValues()) ? REASON_SHOWN : "")
            }
          />
          {grain ? (
            <HarvestPicker
              form={form}
              name="destinationHarvest"
              crop={crop}
              suggested={
                !destinationHarvestManual &&
                values.destinationHarvest != null &&
                values.destinationHarvest === stock.destinationSuggestion
              }
              onPicked={() => setDestinationHarvestManual(true)}
            />
          ) : null}
        </>
      ) : null}
      {toCompany ? (
        <>
          <FormField
            control={form.control}
            name="destinationCompany"
            label="Companhia de destino"
            render={({ field, controlProps }) => (
              <Select
                value={field.value ?? ""}
                onValueChange={(next) => {
                  field.onChange(next);
                  form.setValue("destinationProduct", null);
                  form.setValue("destinationOwner", COMPANY_OWNER);
                  form.setValue("destinationHarvest", WITHOUT_HARVEST);
                  setDestinationProductTouched(false);
                }}
                onOpenChange={(open) => {
                  if (!open) field.onBlur();
                }}
              >
                <SelectTrigger {...controlProps} ref={field.ref} className="w-full">
                  <SelectValue placeholder="Escolha a companhia" />
                </SelectTrigger>
                <SelectContent position="popper" align="start">
                  {otherCompanies.map((company) => (
                    <SelectItem key={company.id} value={company.id}>
                      {company.name}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            )}
          />
          {destinationCompany ? (
            <>
              <FormField
                control={form.control}
                name="destinationProduct"
                label="Produto no destino"
                render={({ field, controlProps }) => (
                  <ProductCombobox
                    {...controlProps}
                    ref={field.ref}
                    value={field.value}
                    onChange={(next) => {
                      field.onChange(next);
                      setDestinationProductTouched(true);
                    }}
                    onBlur={field.onBlur}
                    companyId={destinationCompany}
                    category={product?.category}
                    subcategory={product?.subcategory ?? undefined}
                    unit={product?.unit}
                  />
                )}
              />
              <OwnerPicker
                form={form}
                name="destinationOwner"
                label="Dono no destino"
                optional
                companyId={destinationCompany}
              />
              {grain ? (
                <HarvestPicker
                  form={form}
                  name="destinationHarvest"
                  label="Safra no destino"
                  crop={crop}
                  companyId={destinationCompany}
                  suggested={false}
                  onPicked={() => undefined}
                />
              ) : null}
            </>
          ) : null}
        </>
      ) : null}
    </FieldSet>
  );

  const costField =
    takesCost(kind, direction) && product && !grain ? (
      <FormField
        control={form.control}
        name="cost"
        label="Custo total"
        description={COST_HELP}
        note={
          perUnit !== null ? (
            <span aria-live="polite" className="tabular-nums">
              {`Custo por ${unitSymbol}: ${formatMoney(perUnit)}`}
            </span>
          ) : undefined
        }
        render={({ field, controlProps }) => (
          <MoneyInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
          />
        )}
      />
    ) : null;

  const usedInField =
    (kind === "exit" || kind === "loss") && product && !grain && !byApplication ? (
      <FormField
        control={form.control}
        name="usedInHarvest"
        label="Usado na safra"
        optional
        render={({ field, controlProps }) => (
          <HarvestSelect
            {...controlProps}
            aria-required={undefined}
            ref={field.ref}
            value={field.value}
            onChange={(next) => {
              field.onChange(next);
              setUsedInTouched(true);
            }}
            onBlur={field.onBlur}
            clearLabel="Limpar usado na safra"
          />
        )}
      />
    ) : null;

  const reasonField = reasonRequired ? (
    <FormField
      control={form.control}
      name="reason"
      label="Motivo"
      description="Explique em poucas palavras o que aconteceu."
      render={({ field, controlProps }) => (
        <Textarea {...controlProps} {...field} rows={2} maxLength={200} />
      )}
    />
  ) : null;

  const details = (
    <Collapsible open={showDetails} onOpenChange={setDetailsOpen}>
      <CollapsibleTrigger asChild>
        <Button
          type="button"
          variant="ghost"
          className="-ml-2.5 h-auto min-h-11 flex-col items-start gap-0 py-2 md:min-h-10"
        >
          <span className="flex items-center gap-2">
            <ChevronDown
              aria-hidden="true"
              className={cn("transition-transform", showDetails && "rotate-180")}
            />
            Mais detalhes <span className="font-normal text-muted-foreground">(opcional)</span>
          </span>
          <span className="pl-6 text-sm font-normal text-muted-foreground">
            {["Data e hora", kind === "exit" ? "Comprador" : null, reasonRequired ? null : "Motivo"]
              .filter(Boolean)
              .join(" · ")}
          </span>
        </Button>
      </CollapsibleTrigger>
      <CollapsibleContent className="flex flex-col gap-4 pt-4">
        <FieldSet className="gap-0">
          <FieldLegend variant="label">Data e hora</FieldLegend>
          <div className="grid gap-4 sm:grid-cols-[1fr_8rem]">
            <FormField
              control={form.control}
              name="date"
              label="Data"
              render={({ field, controlProps }) => (
                <DateInput
                  {...controlProps}
                  aria-required={undefined}
                  ref={field.ref}
                  name={field.name}
                  value={field.value}
                  onChange={(next) => {
                    form.setValue("whenChanged", true);
                    field.onChange(next);
                  }}
                  onBlur={field.onBlur}
                />
              )}
            />
            <FormField
              control={form.control}
              name="time"
              label="Hora"
              render={({ field, controlProps }) => (
                <TimeInput
                  {...controlProps}
                  aria-required={undefined}
                  ref={field.ref}
                  name={field.name}
                  value={field.value}
                  onBlur={field.onBlur}
                  onChange={(next) => {
                    form.setValue("whenChanged", true);
                    field.onChange(next);
                  }}
                />
              )}
            />
          </div>
        </FieldSet>
        {kind === "exit" ? (
          <FormField
            control={form.control}
            name="counterparty"
            label="Comprador"
            optional
            render={({ field, controlProps }) => (
              <PartnerCombobox
                {...controlProps}
                aria-required={undefined}
                ref={field.ref}
                value={field.value}
                onChange={(next) => field.onChange(next)}
                onBlur={field.onBlur}
                clearLabel="Limpar comprador"
              />
            )}
          />
        ) : null}
        {reasonRequired ? null : (
          <FormField
            control={form.control}
            name="reason"
            label="Motivo"
            optional
            description="Explique em poucas palavras o que aconteceu."
            render={({ field, controlProps }) => (
              <Textarea
                {...controlProps}
                aria-required={undefined}
                {...field}
                rows={2}
                maxLength={200}
              />
            )}
          />
        )}
      </CollapsibleContent>
    </Collapsible>
  );

  const steps: StepDefinition<MovementFormInput>[] = [
    {
      id: "tipo",
      title: MOVEMENT_STEPS.kind,
      fields: ["kind", "transferType", "direction"],
      render: () => kindFields,
    },
    {
      id: "produto",
      title: MOVEMENT_STEPS.product,
      fields: PRODUCT_FIELDS,
      appliesWhen: (current) => current.kind !== "transfer",
      render: () => (
        <>
          {earlierRecordActions}
          {missingAlert}
          {blockingNotice}
          {productField}
          {applicationNotice}
          <OwnerPicker form={form} name="owner" label="De quem é o estoque" />
          {originHarvest}
          {quantityField}
          {costField}
          {usedInField}
          {reasonField}
          {details}
        </>
      ),
    },
    {
      id: "origem",
      title: MOVEMENT_STEPS.product,
      fields: ["product", "owner", "harvest", "quantity"],
      appliesWhen: (current) => current.kind === "transfer",
      render: () => originFields,
    },
    {
      id: "destino",
      title: MOVEMENT_STEPS.destination,
      fields: DESTINATION_FIELDS,
      appliesWhen: (current) => current.kind === "transfer",
      render: () => (
        <>
          {earlierRecordActions}
          {missingAlert}
          {blockingNotice}
          {noLongerNegative ? (
            <Alert variant="warning" role="status">
              <TriangleAlert aria-hidden="true" />
              <AlertDescription>{NO_LONGER_NEGATIVE}</AlertDescription>
            </Alert>
          ) : null}
          {destinationFields}
          {reasonField}
          {details}
        </>
      ),
    },
  ];

  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader
        title={TITLE}
        breadcrumb={
          <div className="max-sm:hidden">
            <PageBreadcrumb trail={canReadMovements ? TRAIL : [{ label: TRAIL[0].label }]} current={TITLE} />
          </div>
        }
      />
      <p aria-live="polite" className="sr-only">
        {announcement}
      </p>
      <StepForm
        form={form}
        steps={steps}
        mode="steps"
        formId={FORM_ID}
        draftVersion={DRAFT_VERSION}
        submitLabel={kindText ? kindText.submit : TITLE}
        pendingLabel={PENDING_LABEL}
        onSubmit={onSubmit}
        onCancel={() => router.push(leavePath)}
        apiErrors={apiErrors(transferType)}
        another={
          blockers.length > 0
            ? undefined
            : {
                label: ANOTHER_LABEL,
                pendingLabel: PENDING_LABEL,
                announcement: () => cleared.current,
              }
        }
        hasPreset={hasPreset}
        filledByForm={["productCategory", "harvest", "destinationHarvest", "destinationProduct", "usedInHarvest", "salePrice"]}
        submitDisabled={blockers.length > 0}
        submitDescribedBy={blockers.length > 0 ? blockingId : undefined}
      />
      {negativeBalance.dialog}
    </div>
  );
}

export function MovementFormPage() {
  const canCreate = useCanAny(REGISTER_MOVEMENT);
  const companyId = useActiveCompany()?.company.id;
  return canCreate ? <MovementForm key={companyId} /> : <ForbiddenState />;
}
