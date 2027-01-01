"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleAlert, CircleCheck, Lock, Plus, Trash2, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useEffect, useId, useRef, useState, type ReactNode, type RefObject } from "react";
import { useFieldArray, useForm, useFormState, useWatch, type Path } from "react-hook-form";

import type { ComboboxOption } from "@/components/shared/async-combobox";
import { CANCEL_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { DISCARD_CHANGES } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { EmptyValue, Money } from "@/components/shared/formatted-values";
import { MoneyInput } from "@/components/shared/money-input";
import { NotFoundState } from "@/components/shared/not-found-state";
import { OptionCombobox } from "@/components/shared/option-combobox";
import { PageBreadcrumb, type PageBreadcrumbProps } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { QuantityInput } from "@/components/shared/quantity-input";
import { SubmitButton } from "@/components/shared/submit-button";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Textarea } from "@/components/ui/textarea";
import { useCan } from "@/lib/account/active-company-context";
import { ApiError, errorMessage, isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { valueOf } from "@/lib/grain-value";
import { notify } from "@/lib/notify";
import { usePageError } from "@/lib/page-hold";
import { harvestText } from "@/lib/records/harvests";
import { returnedAdvance } from "@/lib/records/returned-advance";
import { useMediaQuery } from "@/lib/use-media-query";

import { useContractCandidates } from "../api/contracts";
import { saleKeys } from "../api/keys";
import {
  saleQueryOptions,
  useAllocationSuggestion,
  useSetSaleAllocations,
  type AllocationSuggestion,
  type Sale,
  type SplitCandidate,
} from "../api/sales";
import { offerOnArrival } from "../lib/advance-offers";
import { buyerName, operationTitle, sacksText, spotDueSentence, ticketText } from "../lib/commercial";
import { TO_BE_FIXED_LABEL, contractCountText, contractShortName, contractTitle } from "../lib/contracts";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { COMMERCIAL_PATHS, contractPath, newContractPath, salePath, titleHref } from "../lib/paths";
import {
  ALLOCATION_STATUS_TEXTS,
  MAX_SPLIT_LINES,
  REMAINDER_NOTE_TEXT,
  errorTitleId,
  excessOf,
  gramsOf,
  hasSettledFixation,
  hasSettledPart,
  kgAndSacks,
  keptDueDate,
  keptPrice,
  kgText,
  lineDueDate,
  overContractText,
  remainderPriceOf,
  overContractTexts,
  partName,
  restFor,
  saleParts,
  splitBody,
  splitChanged,
  splitChanges,
  splitRedoQuestion,
  splitSum,
  startingLines,
  type Named,
} from "../lib/sale-split";
import { rowBlur } from "../lib/row-blur";
import { useSettlementAdvice } from "../lib/settlement-advice";
import { usePoliteText } from "../lib/use-polite-text";
import { useSaleHasNote } from "../lib/use-sale-has-note";
import { oneParagraph, characterCount } from "../schemas/not-charged-schema";
import {
  SALE_SPLIT_MESSAGES,
  SPLIT_REASON_MAX,
  saleSplitSchema,
  type SaleSplitInput,
  type SaleSplitValues,
} from "../schemas/sale-split-schema";
import { UNCONFIRMED_CODE, useConfirmInForm, type FormQuestion } from "./confirm-in-form";
import { BlocksSkeleton, InfoNotice, RefreshAlert, TitleSkeleton } from "./detail-parts";
import { useDueDate } from "./due-date-field";
import { ContractStatusBadge, ToBeFixedBadge } from "./finance-badges";
import { SalePriceDialog } from "./sale-price-dialog";

export const SALE_SPLIT_TEXTS = {
  title: "Dividir a venda entre contratos",
  crumb: "Dividir entre contratos",
  crumbFromContract: "Dividir ticket",
  sales: "Vendas",
  contracts: "Contratos",
  caption: "Contratos desta venda",
  add: "Adicionar contrato",
  most: "A venda aceita no máximo 20 contratos.",
  useRest: "Usar o que falta",
  fixations: "Preço pelas fixações do contrato",
  locked: "Linha travada",
  settled: "Esta venda já tem recebimento. Estorne as baixas para mudar a divisão.",
  deducted: "Esta venda tem abatimento de adiantamento. Desfaça o abatimento para mudar a divisão.",
  seeTitle: "Ver a conta",
  fixationPaid: "A conta da fixação já tem baixa: a parte paga não pode sair deste contrato.",
  fixationBelow:
    "A conta da fixação ficaria abaixo do que já foi recebido. Estorne as baixas antes ou deixe mais peso neste contrato.",
  noted:
    "Esta venda já tem nota fiscal. A divisão só muda como correção, com o motivo, e sem mudar o valor total nem as parcelas da nota.",
  reason: "Motivo da correção",
  reasonHelp: "Fica no histórico da venda, com a divisão de antes e a de depois.",
  byHand: "A divisão entre contratos é feita por você. Confira as quantidades.",
  byValue:
    'O comprador tem contrato por valor aberto. Ele só recebe a carga inteira, por isso não aparece aqui: para usar, abra a venda e clique em "Definir comprador e preço".',
  suggested:
    "Esta divisão é uma sugestão: preenche os contratos na ordem da entrega, até o que falta em cada um. Confira e mude o que for preciso antes de salvar.",
  remainder: "A parte sem contrato",
  remainderPrice: "Preço por saca da parte sem contrato",
  perSack: "por saca",
  noPrice: "Sem preço, esta parte não gera conta a receber.",
  dueUnread: "Não foi possível ver o vencimento: ele é calculado ao salvar.",
  changes: "O que muda ao salvar",
  submit: "Salvar divisão",
  pending: "Salvando…",
  saved: "Divisão salva.",
  unchanged: "Alterações salvas.",
  priced: "Venda precificada.",
  overTitle: "Lançar acima do contrato?",
  overConfirm: "Lançar acima do contrato",
  noBuyer: "Defina o comprador antes de dividir: só entram contratos do comprador da venda.",
  define: "Definir comprador e preço",
  producer: "Venda para produtor pela lousa não vai para contrato.",
  noHarvest: "Esta venda saiu sem safra, e contratos são de uma safra.",
  back: "Voltar para a venda",
};

const CONTRACT_SEARCH = "Buscar contrato";

const LINE_FIELDS: Partial<Record<string, Path<SaleSplitInput>>> = { remainder_price_per_sack: "remainder" };
for (let index = 0; index < MAX_SPLIT_LINES; index += 1) {
  LINE_FIELDS[`allocations[${index}].contract_id`] = `lines.${index}.contract`;
  LINE_FIELDS[`allocations[${index}].quantity`] = `lines.${index}.quantity`;
}

const API_ERRORS: ApiErrorOptions<SaleSplitInput> = {
  fields: LINE_FIELDS,
  codes: {
    [UNCONFIRMED_CODE]: "none",
    conflict: "none",
    sale_not_pending: "none",
    allocation_exceeds_sale: "none",
    title_has_settlements: "none",
    sale_split_locked: "none",
    sale_allocation_locked: "none",
    sale_invoiced_value_change: "none",
    sale_invoiced_terms_change: "none",
    sale_split_mismatch: "none",
    allocation_over_contract: "alert",
    contract_mismatch: "alert",
    contract_harvest_mismatch: "alert",
    contract_closed: "alert",
    contract_by_value_part: "alert",
    not_found: "alert",
    forbidden: "alert",
  },
};

const SETTLED_CODES: readonly string[] = ["title_has_settlements", "sale_split_locked"];

const FOOTER_CODES: readonly string[] = [
  "sale_invoiced_value_change",
  "sale_invoiced_terms_change",
  "sale_split_mismatch",
];

const REFRESH_CODES: readonly string[] = ["conflict", "sale_not_pending", "allocation_exceeds_sale"];

function atItsLine(error: ApiError, message: string, hasRemainder: boolean): ApiError | null {
  const path = error.field ? LINE_FIELDS[error.field] : undefined;
  if (!path || (path === "remainder" && !hasRemainder)) return null;
  return new ApiError({ status: 422, code: "invalid", message, field: error.field });
}

type Origin = { href: string; breadcrumb: PageBreadcrumbProps };

function saleOriginOf(sale: Sale | null, id: string): Origin {
  return {
    href: salePath(id),
    breadcrumb: {
      trail: [
        { label: SALE_SPLIT_TEXTS.sales, href: COMMERCIAL_PATHS.sales },
        { label: operationTitle("Venda", sale?.product_name ?? null), href: salePath(id) },
      ],
      current: SALE_SPLIT_TEXTS.crumb,
    },
  };
}

function contractOriginOf(candidate: { id: string; name: string }): Origin {
  return {
    href: contractPath(candidate.id),
    breadcrumb: {
      trail: [
        { label: SALE_SPLIT_TEXTS.contracts, href: COMMERCIAL_PATHS.contracts },
        { label: candidate.name, href: contractPath(candidate.id) },
      ],
      current: SALE_SPLIT_TEXTS.crumbFromContract,
    },
  };
}

function headerText(sale: Sale): string {
  return [
    sale.ticket_id ? ticketText(sale.ticket_scale_code) : "Saída manual",
    buyerName(sale),
    sale.harvest_name,
    formatCalendarDate(sale.sold_on),
  ]
    .filter(Boolean)
    .join(" · ");
}

function SplitPageFrame({ origin, sale, children }: { origin: Origin; sale: Sale; children: ReactNode }) {
  return (
    <div className="mx-auto flex w-full max-w-4xl min-w-0 flex-col gap-6">
      <PageHeader
        className="pb-0"
        title={SALE_SPLIT_TEXTS.title}
        breadcrumb={<PageBreadcrumb {...origin.breadcrumb} />}
        description={<span className="wrap-anywhere">{headerText(sale)}</span>}
      />
      {children}
    </div>
  );
}

type Row = {
  candidate: SplitCandidate | null;
  named: Named | null;
  overSaved: boolean;
  fixationPaid: boolean;
  name: string | null;
  price: number | null;
  toBeFixed: boolean;
  closed: boolean;
  dueOn: string | null;
  lockedTitle: string | null;
  locked: boolean;
};

function rowOf(contractId: string | null, sale: Sale, candidates: readonly SplitCandidate[]): Row {
  const candidate = candidates.find((each) => each.contract_id === contractId) ?? null;
  const part = sale.allocations.find((each) => each.contract_id === contractId) ?? null;
  const named = candidate ?? (part ? partName(part) : null);
  return {
    candidate,
    named,
    overSaved: part?.over_contract === true,
    fixationPaid:
      part?.contract_pricing === "to_be_fixed" &&
      hasSettledFixation(sale) &&
      sale.allocations.filter((each) => each.contract_pricing === "to_be_fixed").length === 1,
    name: named ? contractTitle({ kind: "sale", number: named.number, partner_name: named.partner_name }) : null,
    price: candidate?.price_per_sack ?? part?.contract_price_per_sack ?? null,
    toBeFixed: (candidate?.pricing ?? part?.contract_pricing) === "to_be_fixed",
    closed: candidate === null && part?.contract_status === "closed",
    dueOn: candidate ? lineDueDate(candidate, sale.sold_on) : null,
    locked: part?.title_has_settlements === true,
    lockedTitle: part?.title_has_settlements === true ? part.title_id : null,
  };
}

function SplitSummary({ id, sum, total }: { id: string; sum: number; total: number }) {
  const allocated = `Alocado ${kgAndSacks(sum)} de ${kgText(total)}`;
  const over = sum > total;
  const lines = over
    ? [`A soma passa do peso do ticket em ${kgText(sum - total)}.`, allocated]
    : sum === total
      ? [`${allocated} · ${ALLOCATION_STATUS_TEXTS.allocated}`]
      : [
          sum === 0 ? allocated : `${allocated} · ${ALLOCATION_STATUS_TEXTS.partial}`,
          `Não alocado ${kgAndSacks(total - sum)}`,
        ];
  const polite = usePoliteText(lines.join(" "));
  const Icon = over ? CircleAlert : sum === total ? CircleCheck : TriangleAlert;
  return (
    <>
      <Alert
        id={id}
        role={undefined}
        variant={over ? "destructive" : sum === total ? "success" : "warning"}
        className="py-2"
      >
        <Icon aria-hidden="true" />
        <AlertDescription className="tabular-nums">
          {lines.map((line) => (
            <span key={line} className="block">
              {line}
            </span>
          ))}
        </AlertDescription>
      </Alert>
      <p role="status" className="sr-only">
        {polite}
      </p>
    </>
  );
}

function SplitActions({
  onCancel,
  blocked,
  describedBy,
  submitRef,
  summary,
}: {
  onCancel: () => void;
  blocked: boolean;
  describedBy: string;
  submitRef: RefObject<HTMLButtonElement | null>;
  summary: ReactNode;
}) {
  const { isDirty } = useFormState();
  const [discarding, setDiscarding] = useState(false);
  return (
    <div
      data-slot="form-actions"
      data-bottom-actions
      className="sticky bottom-0 z-10 -mx-4 flex flex-col gap-2 border-t bg-background p-4 pb-[calc(1rem+env(safe-area-inset-bottom))] md:mx-0 md:flex-row md:items-center md:justify-between md:px-0"
    >
      <div className="min-w-0 md:flex-1">{summary}</div>
      <div className="flex flex-col-reverse gap-2 md:flex-row">
        <Button type="button" variant="outline" onClick={() => (isDirty ? setDiscarding(true) : onCancel())}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton
          ref={submitRef}
          pendingLabel={SALE_SPLIT_TEXTS.pending}
          aria-disabled={blocked || undefined}
          aria-describedby={describedBy}
          className="aria-disabled:cursor-not-allowed aria-disabled:opacity-50"
          onClick={(event) => {
            if (blocked) event.preventDefault();
          }}
        >
          {SALE_SPLIT_TEXTS.submit}
        </SubmitButton>
      </div>
      <ConfirmDialog
        open={discarding}
        onOpenChange={setDiscarding}
        title={DISCARD_CHANGES.title}
        description={DISCARD_CHANGES.description}
        confirmLabel={DISCARD_CHANGES.confirm}
        cancelLabel={DISCARD_CHANGES.cancel}
        onConfirm={onCancel}
      />
    </div>
  );
}

function SplitEditor({
  sale,
  suggestion,
  fromContract,
  origin,
  onRefresh,
}: {
  sale: Sale;
  suggestion: AllocationSuggestion;
  fromContract: string | null;
  origin: Origin;
  onRefresh: () => void;
}) {
  const router = useRouter();
  const baseId = useId();
  const summaryId = `${baseId}-summary`;
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const canCreate = useCan("contract:create");
  const canSeeTitles = useCan("title:read");
  const advice = useSettlementAdvice();
  const save = useSetSaleAllocations(sale.id);
  const { candidates } = suggestion;
  const [start] = useState(() => startingLines(sale, suggestion, fromContract));
  const [blocking, setBlocking] = useState<{
    message: string;
    refresh: boolean;
    titleId: string | null;
    atFooter?: boolean;
  } | null>(null);
  const noteRead = useSaleHasNote(sale.id);
  const [reasonAsked, setReasonAsked] = useState<boolean | null>(null);
  const needsReason = reasonAsked ?? noteRead === true;
  const [announcement, setAnnouncement] = useState("");
  const addButton = useRef<HTMLButtonElement>(null);
  const form = useForm<SaleSplitInput, unknown, SaleSplitValues>({
    resolver: zodResolver(saleSplitSchema(sale.quantity, (values) => needsReason && splitChanged(values, sale))),
    mode: "onTouched",
    defaultValues: { lines: start.lines, remainder: keptPrice(sale), reason: "" },
  });
  const { fields, append, remove } = useFieldArray({ control: form.control, name: "lines" });
  const [watchedLines, remainder, reason] = useWatch({ control: form.control, name: ["lines", "remainder", "reason"] });
  const lines = watchedLines ?? [];
  const sum = splitSum(lines);
  const rest = sale.quantity - sum;
  const remainderPrice = remainderPriceOf({ lines, remainder }, sale);
  const billClosed = sale.contract_id === null && sale.title_id !== null && sale.title_next_due_on === null;
  const billDue = billClosed
    ? null
    : keptDueDate(
        sale,
        lines.map((line) => line.contract),
      );
  const standardDue = useDueDate({
    word: "receber",
    date: rest > 0 && remainderPrice > 0 && billDue === null && !billClosed ? sale.sold_on : null,
    pricedLater: true,
  });
  const remainderDue = billDue
    ? spotDueSentence(billDue, "receber")
    : standardDue.failed
      ? SALE_SPLIT_TEXTS.dueUnread
      : standardDue.sentence;
  const hasLocked = hasSettledPart(sale);
  const lockedText = advice(returnedAdvance(sale) > 0 ? SALE_SPLIT_TEXTS.deducted : SALE_SPLIT_TEXTS.settled);
  const openContracts = useContractCandidates(
    { kind: "sale", partnerId: sale.buyer_id, productId: sale.product_id, harvestId: sale.harvest_id },
    { enabled: sale.status === "pending" && sale.allocations.length === 0 },
  );
  const hasByValue = openContracts.data?.data.some((contract) => contract.quantity === null) === true;
  const backToLine = useRef<number | null>(null);
  const saveButton = useRef<HTMLButtonElement>(null);
  const confirmation = useConfirmInForm({
    onBack: () => {
      window.setTimeout(() => {
        if (backToLine.current === null) saveButton.current?.focus();
        else form.setFocus(`lines.${backToLine.current}.quantity`);
      }, 0);
    },
  });

  useEffect(() => {
    if (start.focus === null) return;
    const index = start.focus;
    const contract = start.lines[index]?.contract ?? null;
    const timer = window.setTimeout(() => {
      form.setFocus(contract === null ? `lines.${index}.contract` : `lines.${index}.quantity`);
      const candidate = candidates.find((each) => each.contract_id === contract);
      if (candidate) setAnnouncement(`Linha do contrato ${contractShortName(candidate)} pronta.`);
    }, 0);
    return () => window.clearTimeout(timer);
  }, [form, start, candidates]);

  const live = (index: number) => () => index < form.getValues("lines").length;

  const optionsFor = (index: number): ComboboxOption[] =>
    candidates.map((candidate) => {
      const taken = lines.findIndex((line, position) => position !== index && line.contract === candidate.contract_id);
      const price =
        candidate.pricing === "to_be_fixed" || candidate.price_per_sack === null
          ? TO_BE_FIXED_LABEL
          : `${formatMoney(candidate.price_per_sack)} / sc`;
      return {
        value: candidate.contract_id,
        label: contractTitle({ kind: "sale", number: candidate.number, partner_name: candidate.partner_name }),
        description:
          taken >= 0
            ? `Já está na linha ${taken + 1}.`
            : [sacksText(candidate.quantity), price, `Falta entregar ${sacksText(candidate.remaining)}`].join(" · "),
        disabled: taken >= 0,
      };
    });

  const onSubmit = async (values: SaleSplitValues) => {
    setBlocking(null);
    const typed = form.getValues();
    const leave = (message: string) => {
      notify.success(message);
      router.push(origin.href);
    };
    if (!splitChanged(typed, sale)) {
      leave(SALE_SPLIT_TEXTS.unchanged);
      return;
    }
    const confirmed = { end: false, over: [] as string[] };
    const hasRemainder = splitSum(typed.lines) < sale.quantity;
    const put = (over: boolean) =>
      save.mutateAsync(splitBody(values, sale.version, { over, end: confirmed.end, note: values.reason }));
    const send = async () => {
      const saved = await put(false).catch((error: unknown) => {
        if (!isApiError(error) || error.code !== "allocation_over_contract") throw error;
        const seen = overContractTexts(error, candidates).every((text) => confirmed.over.includes(text));
        if (!seen) throw error;
        return put(true);
      });
      if (origin.href === salePath(sale.id)) offerOnArrival(saved);
      leave(
        saved.status === "priced" && sale.status !== "priced" && origin.href === salePath(sale.id)
          ? SALE_SPLIT_TEXTS.priced
          : SALE_SPLIT_TEXTS.saved,
      );
    };
    const redoQuestion = (): FormQuestion => {
      confirmed.end = true;
      backToLine.current = null;
      return splitRedoQuestion(splitChanges(typed, sale, candidates));
    };
    const questionFor = (error: unknown): FormQuestion | null => {
      if (!isApiError(error)) return null;
      if (error.code === "sale_split_confirmation_required" && !confirmed.end) return redoQuestion();
      if (error.code !== "allocation_over_contract") return null;
      confirmed.over = overContractTexts(error, candidates);
      const refused = /^allocations\[(\d+)\]/.exec(error.field ?? "");
      backToLine.current = refused ? Number(refused[1]) : 0;
      return {
        title: SALE_SPLIT_TEXTS.overTitle,
        lines: [
          ...confirmed.over,
          confirmed.over.length > 1
            ? "Eles passam a aparecer como “Acima do contrato”."
            : "Ele passa a aparecer como “Acima do contrato”.",
        ],
        confirmLabel: SALE_SPLIT_TEXTS.overConfirm,
      };
    };
    try {
      let question = sale.status === "priced" ? redoQuestion() : null;
      for (;;) {
        try {
          await (question ? confirmation.ask(question, send) : send());
          return;
        } catch (error) {
          question = questionFor(error);
          if (!question) throw error;
        }
      }
    } catch (error) {
      if (!isApiError(error)) throw error;
      const titleId = errorTitleId(error);
      const message =
        titleId !== null && sale.items.some((item) => item.fixation_receivable_id === titleId)
          ? advice(SALE_SPLIT_TEXTS.fixationBelow)
          : error.message;
      const placed = atItsLine(error, message, hasRemainder);
      if (REFRESH_CODES.includes(error.code)) {
        setBlocking({ message: error.message, refresh: true, titleId: null });
      } else if (placed) throw placed;
      else if (SETTLED_CODES.includes(error.code)) {
        setBlocking({ message, refresh: false, titleId });
      } else if (FOOTER_CODES.includes(error.code)) {
        setBlocking({ message: error.message, refresh: false, titleId: null, atFooter: true });
      } else if (error.code === "sale_allocation_locked") {
        setReasonAsked(true);
        setBlocking({ message: error.message, refresh: false, titleId: null });
        throw new ApiError({ status: 422, code: "invalid", message: SALE_SPLIT_MESSAGES.reason, field: "reason" });
      } else if (error.code === "invalid" && error.field === "correction") setReasonAsked(false);
      throw error;
    }
  };

  const lineLabel = (text: string, index: number, suffix = "") => (
    <>
      {text} <span className="sr-only">{`da linha ${index + 1}${suffix}`}</span>
    </>
  );

  const overWarning = (index: number, { candidate, named, overSaved }: Row) => {
    const excess = candidate ? excessOf(candidate, gramsOf(lines[index]?.quantity ?? null)) : null;
    if (!named || excess === 0 || (excess === null && !overSaved)) return null;
    return (
      <p className="flex items-start gap-1.5 text-sm text-warning">
        <TriangleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
        <span>{overContractText({ number: named.number, partner_name: named.partner_name, excess })}</span>
      </p>
    );
  };

  const contractField = (index: number, row: Row, hideLabel: boolean) => {
    if (row.locked) {
      return (
        <div className="flex flex-col gap-1">
          <p className="flex items-start gap-1.5 wrap-anywhere">
            <Lock aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
            <span>
              <span className="sr-only">{`${SALE_SPLIT_TEXTS.locked}: `}</span>
              {row.name}
            </span>
          </p>
          <p className="text-sm text-muted-foreground">{lockedText}</p>
          {row.lockedTitle && canSeeTitles ? (
            <TextLink href={titleHref(row.lockedTitle, "receivable")} className="self-start text-sm">
              {SALE_SPLIT_TEXTS.seeTitle}
            </TextLink>
          ) : null}
          {overWarning(index, row)}
        </div>
      );
    }
    return (
      <div className="flex flex-col gap-1">
        <FormField
          control={form.control}
          name={`lines.${index}.contract`}
          hideLabel={hideLabel}
          label={lineLabel("Contrato", index)}
          render={({ field, controlProps }) => (
            <OptionCombobox
              {...controlProps}
              ref={field.ref}
              value={field.value}
              onChange={field.onChange}
              onBlur={rowBlur(field.onBlur, live(index))}
              options={optionsFor(index)}
              selectedLabel={row.name}
              placeholder="Escolha o contrato"
              searchLabel={CONTRACT_SEARCH}
              emptyText={`Nenhum contrato de venda ${hasByValue ? "por quantidade " : ""}aberto de ${buyerName(sale)} para a ${harvestText(sale.harvest_name ?? "Safra removida")}.`}
              emptyAction={
                canCreate ? (
                  <TextLink
                    href={newContractPath({
                      kind: "sale",
                      product: sale.product_id,
                      harvest: sale.harvest_id ?? undefined,
                    })}
                  >
                    Cadastrar contrato
                  </TextLink>
                ) : undefined
              }
              countText={contractCountText}
            />
          )}
        />
        {row.candidate ? (
          <p className="text-sm text-muted-foreground">
            {`Falta entregar ${sacksText(row.candidate.remaining)}`}
          </p>
        ) : null}
        {row.closed ? (
          <span>
            <ContractStatusBadge status="closed" />
          </span>
        ) : null}
        {row.fixationPaid ? <p className="text-sm text-muted-foreground">{SALE_SPLIT_TEXTS.fixationPaid}</p> : null}
        {overWarning(index, row)}
      </div>
    );
  };

  const quantityField = (index: number, row: Row, hideLabel: boolean) => {
    const value = lines[index]?.quantity ?? null;
    const grams = gramsOf(value);
    const sacksId = `${baseId}-sacks-${index}`;
    if (row.locked) {
      return (
        <p className="flex flex-col tabular-nums md:items-end">
          <span>{kgText(grams)}</span>
          <span className="text-sm text-muted-foreground">{sacksText(grams)}</span>
        </p>
      );
    }
    const free = restFor(lines, index, sale.quantity);
    return (
      <div className="flex flex-col gap-1">
        <FormField
          control={form.control}
          name={`lines.${index}.quantity`}
          hideLabel={hideLabel}
          label={lineLabel("Quantidade", index, ", em kg")}
          render={({ field, controlProps }) => (
            <QuantityInput
              {...controlProps}
              aria-describedby={[controlProps["aria-describedby"], sacksId].filter(Boolean).join(" ")}
              ref={field.ref}
              name={field.name}
              unit="kg"
              value={field.value}
              onChange={field.onChange}
              onBlur={rowBlur(field.onBlur, live(index))}
            />
          )}
        />
        <p id={sacksId} className="text-sm text-muted-foreground tabular-nums md:text-right">
          {sacksText(grams)}
        </p>
        {free > 0 && free !== value ? (
          <Button
            type="button"
            variant="ghost"
            size="sm"
            className="max-md:h-11 max-md:w-full md:self-end"
            aria-label={`${SALE_SPLIT_TEXTS.useRest} na linha ${index + 1}: ${kgText(free)}`}
            onClick={() => {
              form.setValue(`lines.${index}.quantity`, free, { shouldDirty: true, shouldValidate: true });
              form.setFocus(`lines.${index}.quantity`);
            }}
          >
            {SALE_SPLIT_TEXTS.useRest}
          </Button>
        ) : null}
      </div>
    );
  };

  const priceValue = (row: Row) => {
    if (row.toBeFixed) return <ToBeFixedBadge />;
    return row.name === null ? <EmptyValue /> : <Money value={row.price} per="sc" />;
  };

  const lineValue = (index: number, row: Row) => {
    const grams = gramsOf(lines[index]?.quantity ?? null);
    if (row.toBeFixed) return <span className="text-sm">{SALE_SPLIT_TEXTS.fixations}</span>;
    if (row.price === null || grams === 0) return <EmptyValue />;
    return (
      <span className="flex flex-col md:items-end">
        <Money value={valueOf(grams, row.price)} />
        {row.dueOn ? (
          <span className="text-sm text-muted-foreground">{`vence ${formatCalendarDate(row.dueOn)}`}</span>
        ) : null}
      </span>
    );
  };

  const removeButton = (index: number, row: Row) =>
    row.locked ? null : (
      <Button
        type="button"
        variant="ghost"
        size="icon"
        className="max-md:size-11"
        aria-label={`Remover a linha ${index + 1}${row.name ? ` (${row.name})` : ""}`}
        onClick={() => {
          remove(index);
          setAnnouncement(`Linha ${index + 1} removida.`);
          window.setTimeout(() => {
            const next = form.getValues("lines")[index];
            const locked = next ? rowOf(next.contract, sale, candidates).locked : true;
            if (locked) addButton.current?.focus();
            else form.setFocus(`lines.${index}.contract`);
          }, 0);
        }}
      >
        <Trash2 aria-hidden="true" />
      </Button>
    );

  const rows = fields.map((field, index) => ({ key: field.id, row: rowOf(lines[index]?.contract ?? null, sale, candidates) }));
  const full = fields.length >= MAX_SPLIT_LINES;
  const changes = splitChanges({ lines, remainder }, sale, candidates);

  const blockingAlert =
    blocking && !blocking.refresh ? (
      <Alert variant="destructive" role="alert">
        <CircleAlert aria-hidden="true" />
        <AlertDescription className="flex flex-col items-start gap-1">
          <p>{blocking.message}</p>
          {blocking.titleId && canSeeTitles ? (
            <TextLink href={titleHref(blocking.titleId, "receivable")} className="text-current">
              {SALE_SPLIT_TEXTS.seeTitle}
            </TextLink>
          ) : null}
        </AlertDescription>
      </Alert>
    ) : null;

  return (
    <>
      <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-6">
        {blocking?.refresh ? <RefreshAlert message={blocking.message} onRefresh={onRefresh} /> : null}
        {blocking?.atFooter ? null : blockingAlert}
        {needsReason && noteRead ? (
          <Alert variant="warning" role="status">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription>{SALE_SPLIT_TEXTS.noted}</AlertDescription>
          </Alert>
        ) : null}
        <p className="font-medium tabular-nums">{`Peso do ticket ${kgAndSacks(sale.quantity)}`}</p>
        <InfoNotice
          messages={[
            SALE_SPLIT_TEXTS.byHand,
            ...(hasLocked ? [lockedText] : []),
            ...(start.suggested ? [SALE_SPLIT_TEXTS.suggested] : []),
            ...(hasByValue ? [SALE_SPLIT_TEXTS.byValue] : []),
          ]}
        />
        <div className="flex flex-col gap-3">
          {rows.length === 0 ? null : isDesktop ? (
            <div className="surface">
              <Table>
                <caption className="sr-only">{SALE_SPLIT_TEXTS.caption}</caption>
                <TableHeader>
                  <TableRow className="hover:bg-transparent">
                    <TableHead scope="col" className="rounded-tl-lg bg-muted px-3">
                      <span aria-hidden="true">#</span>
                      <span className="sr-only">Linha</span>
                    </TableHead>
                    <TableHead scope="col" className="bg-muted px-3">
                      Contrato
                    </TableHead>
                    <TableHead scope="col" className="bg-muted px-3 text-right">
                      Quantidade
                    </TableHead>
                    <TableHead scope="col" className="bg-muted px-3 text-right">
                      Preço
                    </TableHead>
                    <TableHead scope="col" className="bg-muted px-3 text-right">
                      Valor
                    </TableHead>
                    <TableHead scope="col" className="rounded-tr-lg bg-muted px-3">
                      <span className="sr-only">Ações</span>
                    </TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {rows.map(({ key, row }, index) => (
                    <TableRow key={key} className="hover:bg-transparent">
                      <TableCell className="px-3 py-3 align-top tabular-nums">{index + 1}</TableCell>
                      <TableCell className="w-2/5 px-3 py-2 align-top whitespace-normal">
                        {contractField(index, row, true)}
                      </TableCell>
                      <TableCell className="w-44 px-3 py-2 align-top whitespace-normal">
                        {quantityField(index, row, true)}
                      </TableCell>
                      <TableCell className="px-3 py-3 text-right align-top">{priceValue(row)}</TableCell>
                      <TableCell className="px-3 py-3 text-right align-top whitespace-normal">
                        {lineValue(index, row)}
                      </TableCell>
                      <TableCell className="px-3 py-2 text-right align-top">{removeButton(index, row)}</TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </div>
          ) : (
            <ul aria-label={SALE_SPLIT_TEXTS.caption} className="flex flex-col gap-3">
              {rows.map(({ key, row }, index) => (
                <li key={key} className="flex flex-col gap-3 surface p-3">
                  <div className="flex min-h-11 items-center justify-between gap-2">
                    <p className="font-medium">{`Contrato ${index + 1}`}</p>
                    {removeButton(index, row)}
                  </div>
                  {contractField(index, row, false)}
                  {quantityField(index, row, false)}
                  <div className="flex flex-wrap items-start justify-between gap-2 text-sm">
                    {priceValue(row)}
                    {lineValue(index, row)}
                  </div>
                </li>
              ))}
            </ul>
          )}
          <div className="flex flex-col items-start gap-1">
            <Button
              ref={addButton}
              type="button"
              variant="outline"
              className="max-md:w-full"
              aria-disabled={full || undefined}
              aria-describedby={full ? `${baseId}-most` : undefined}
              onClick={() => {
                if (full) return;
                append({ contract: null, quantity: null }, { focusName: `lines.${fields.length}.contract` });
              }}
            >
              <Plus aria-hidden="true" data-icon="inline-start" />
              {SALE_SPLIT_TEXTS.add}
            </Button>
            {full ? (
              <p id={`${baseId}-most`} className="text-sm text-muted-foreground">
                {SALE_SPLIT_TEXTS.most}
              </p>
            ) : null}
          </div>
        </div>
        {rest > 0 ? (
          <section aria-labelledby={`${baseId}-remainder`} className="flex flex-col gap-3">
            <h2 id={`${baseId}-remainder`} className="text-lg font-semibold">
              {SALE_SPLIT_TEXTS.remainder}
            </h2>
            <FormField
              control={form.control}
              name="remainder"
              optional
              label={SALE_SPLIT_TEXTS.remainderPrice}
              render={({ field, controlProps }) => (
                <MoneyInput
                  {...controlProps}
                  ref={field.ref}
                  name={field.name}
                  value={field.value}
                  onChange={field.onChange}
                  onBlur={field.onBlur}
                  suffix={SALE_SPLIT_TEXTS.perSack}
                  className="sm:max-w-60"
                />
              )}
            />
            {remainder === null && remainderPrice > 0 ? (
              <p className="text-sm text-muted-foreground">
                {`Em branco, fica o preço de hoje: ${formatMoney(remainderPrice)} por saca.`}
              </p>
            ) : null}
            {remainderPrice > 0 ? (
              <p className="text-sm tabular-nums">
                {`Venda avulsa: ${formatMoney(valueOf(rest, remainderPrice))}. `}
                {remainderDue}
              </p>
            ) : (
              <>
                <p className="text-sm text-muted-foreground">{SALE_SPLIT_TEXTS.noPrice}</p>
                <Alert variant="warning" role={undefined}>
                  <TriangleAlert aria-hidden="true" />
                  <AlertDescription>{REMAINDER_NOTE_TEXT}</AlertDescription>
                </Alert>
              </>
            )}
          </section>
        ) : null}
        <section aria-labelledby={`${baseId}-changes`} className="flex flex-col gap-2">
          <h2 id={`${baseId}-changes`} className="text-lg font-semibold">
            {SALE_SPLIT_TEXTS.changes}
          </h2>
          <ul className="list-disc pl-5 text-sm wrap-anywhere">
            {changes.map((text) => (
              <li key={text}>{text}</li>
            ))}
          </ul>
        </section>
        <p role="status" className="sr-only">
          {announcement}
        </p>
        {needsReason ? (
          <FormField
            control={form.control}
            name="reason"
            label={SALE_SPLIT_TEXTS.reason}
            description={SALE_SPLIT_TEXTS.reasonHelp}
            note={
              <span className="block text-right tabular-nums">{`${characterCount(reason ?? "")}/${SPLIT_REASON_MAX}`}</span>
            }
            render={({ field, controlProps }) => (
              <Textarea
                {...controlProps}
                {...field}
                rows={3}
                maxLength={SPLIT_REASON_MAX}
                autoComplete="off"
                onChange={(event) => field.onChange(oneParagraph(event.target.value))}
              />
            )}
          />
        ) : null}
        {blocking?.atFooter ? blockingAlert : null}
        <SplitActions
          onCancel={() => router.push(origin.href)}
          blocked={rest < 0}
          describedBy={summaryId}
          submitRef={saveButton}
          summary={<SplitSummary id={summaryId} sum={sum} total={sale.quantity} />}
        />
      </Form>
      {confirmation.dialog}
    </>
  );
}

function NotSplittable({ message, id }: { message: string; id: string }) {
  return (
    <div className="flex flex-col items-start gap-3">
      <InfoNotice messages={[message]} />
      <Button asChild variant="outline">
        <Link href={salePath(id)}>{SALE_SPLIT_TEXTS.back}</Link>
      </Button>
    </div>
  );
}

function closedMessage(sale: Sale): string | null {
  if (sale.movement_kind === "transfer") return SALE_SPLIT_TEXTS.producer;
  if (sale.status === "canceled") return "Esta venda foi cancelada: a divisão não muda mais.";
  if (sale.status === "reverted") return "Esta venda foi desfeita: a divisão não muda mais.";
  return sale.buyer_id !== null && sale.harvest_id === null ? SALE_SPLIT_TEXTS.noHarvest : null;
}

function LoadingSplit({ id }: { id: string }) {
  return (
    <div className="mx-auto w-full max-w-4xl">
      <div className="pb-3">
        <PageBreadcrumb {...saleOriginOf(null, id).breadcrumb} />
      </div>
      <TitleSkeleton />
      <BlocksSkeleton blocks={3} />
    </div>
  );
}

function SplitLoader({ id }: { id: string }) {
  const queryClient = useQueryClient();
  const [{ contrato, voltar }] = useQueryStates({
    contrato: parseAsString,
    voltar: parseAsStringLiteral(["contrato"] as const),
  });
  const [held, setHeld] = useState<{ sale: Sale; suggestion: AllocationSuggestion } | null>(null);
  const [defining, setDefining] = useState(false);
  const saleQuery = useQuery(saleQueryOptions(id));
  const saleError = usePageError(saleQuery);
  const read = saleQuery.data;
  const splittable = read !== undefined && closedMessage(read) === null && read.buyer_id !== null;
  const suggestionQuery = useAllocationSuggestion(id, { enabled: splittable && held === null });

  if (
    held === null &&
    splittable &&
    suggestionQuery.data &&
    !saleQuery.isFetching &&
    !suggestionQuery.isFetching &&
    !saleQuery.error &&
    !suggestionQuery.error
  ) {
    setHeld({ sale: read, suggestion: suggestionQuery.data });
  }

  const refresh = async () => {
    await queryClient.invalidateQueries({ queryKey: saleKeys.detail(id) });
    setHeld(null);
  };

  if (held) {
    const candidate = held.suggestion.candidates.find((each) => each.contract_id === contrato);
    const part = saleParts(held.sale).find((each) => each.contract_id === contrato);
    const named = candidate ?? (part ? partName(part) : null);
    const origin =
      voltar && contrato && named
        ? contractOriginOf({ id: contrato, name: contractShortName(named) })
        : saleOriginOf(held.sale, id);
    return (
      <SplitPageFrame origin={origin} sale={held.sale}>
        <SplitEditor
          sale={held.sale}
          suggestion={held.suggestion}
          fromContract={contrato}
          origin={origin}
          onRefresh={() => void refresh()}
        />
      </SplitPageFrame>
    );
  }
  if (saleQuery.isPending) return <LoadingSplit id={id} />;
  if (isForbidden(saleError) || isForbidden(suggestionQuery.error)) return <ForbiddenState />;
  if (isNotFound(saleError)) return <NotFoundState listName="vendas" listHref={COMMERCIAL_PATHS.sales} />;
  const failed = saleQuery.error ?? (splittable ? suggestionQuery.error : null);
  if (!read || failed) {
    return (
      <div className="mx-auto w-full max-w-4xl">
        <PageHeader
          title={SALE_SPLIT_TEXTS.title}
          breadcrumb={<PageBreadcrumb {...saleOriginOf(read ?? null, id).breadcrumb} />}
        />
        <ErrorAlert
          message={errorMessage(failed)}
          onRetry={() => void queryClient.invalidateQueries({ queryKey: saleKeys.detail(id) })}
        />
      </div>
    );
  }
  const closed = closedMessage(read);
  if (closed) {
    return (
      <SplitPageFrame origin={saleOriginOf(read, id)} sale={read}>
        <NotSplittable message={closed} id={id} />
      </SplitPageFrame>
    );
  }
  if (read.buyer_id === null) {
    return (
      <SplitPageFrame origin={saleOriginOf(read, id)} sale={read}>
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{SALE_SPLIT_TEXTS.noBuyer}</p>
            <Button type="button" variant="outline" className="text-foreground" onClick={() => setDefining(true)}>
              {SALE_SPLIT_TEXTS.define}
            </Button>
          </AlertDescription>
        </Alert>
        <SalePriceDialog open={defining} onOpenChange={setDefining} sale={read} />
      </SplitPageFrame>
    );
  }
  return <LoadingSplit id={id} />;
}

export function SaleSplitPage({ id }: { id: string }) {
  const canUpdate = useCan("sale:update");
  const canRead = useCan("sale:read");
  const canReadContracts = useCan("contract:read");
  return canUpdate && canRead && canReadContracts ? <SplitLoader id={id} /> : <ForbiddenState />;
}
