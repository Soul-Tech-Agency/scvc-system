"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useRef, useState, type ReactNode, type Ref } from "react";
import { useForm } from "react-hook-form";

import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/formatted-values";
import {
  useNegativeBalanceConfirm,
  type NegativeBalanceContent,
} from "@/components/shared/negative-balance-confirm";
import { isRepeatedBill, repeatedBillContent } from "@/components/shared/repeated-bill";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCaption, TableCell, TableFooter, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { sayReadError } from "@/lib/api/say-read-error";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { invoiceKeys } from "@/lib/records/invoices";
import { shortText } from "@/lib/short-text";
import { useFocusAfterSubmit } from "@/lib/use-focus-after-submit";
import { useReturnFocus } from "@/lib/use-return-focus";
import { cn } from "@/lib/utils";

import {
  createTitleFromNote,
  fetchTitleDraft,
  type RegisteredBill,
  type TitleDraft,
  type TitleKind,
} from "../import/title-draft-api";
import {
  titleFromNoteSchema,
  type TitleFromNoteInput,
  type TitleFromNoteValues,
} from "../schemas/title-from-note-schema";
import { NoteMarkBadges } from "./fiscal-badges";
import { ErrorNotice } from "./page-parts";
import type { Invoice } from "@/lib/records/invoices";

export const DUPLICATAS_TEXTS = {
  caption: "Parcelas das duplicatas",
  category: "Categoria",
  description: "Descrição",
  noteTotal: "Total da nota",
  total: "Total",
  note: "Cria só a conta, com estas parcelas. O estoque não muda.",
  stockItem:
    "Se o item entra no estoque, registre antes em Compras de insumos e ligue a nota; não crie a conta aqui.",
  stockItemAsk:
    "Se o item entra no estoque, não crie a conta aqui: peça a quem pode registrar em Compras de insumos e ligar a nota.",
  cancel: "Cancelar",
  creating: "Criando…",
  created: "Conta criada.",
  alreadyHad: "Esta nota já tinha uma conta.",
  seeTitle: "Ver a conta",
  registered: "Este parceiro já tem registro com este valor:",
  hiddenRecord: "Um registro que você não pode ver",
  registeredHint:
    "Se for o mesmo negócio, não crie outra conta. Para ligar a nota a uma compra, venda ou frete, use Editar.",
  fromProducer:
    "Nota de produtor: esta conta sai sem o desconto do Funrural. Compra de grão se registra em Compras.",
  fileUnread:
    "Não foi possível ler o arquivo guardado desta nota. Confira no DANFE se ela não é uma nota de entrada antes de criar a conta.",
  confirmTitle: "Confira antes de criar a conta",
  partnerMissing: "Cadastre o parceiro da nota antes de criar a conta.",
  registerPartner: "Cadastrar parceiro",
  changed: "A nota mudou. Confira as parcelas e confirme de novo.",
  operationHasTitle: "Esta nota já tem uma compra, uma venda ou um frete, que já gerou a conta.",
  unknown: "Não sabemos se a conta foi criada.",
  check: "Conferir",
  refresh: "Atualizar",
} as const;

export function createLabel(kind: TitleKind): string {
  return kind === "payable" ? "Criar conta a pagar" : "Criar conta a receber";
}

export function titleHref(kind: TitleKind, id: string): string {
  return `/financeiro/contas-a-${kind === "payable" ? "pagar" : "receber"}/${id}`;
}

export type CategoryPickerProps = {
  id: string;
  value: string | null;
  onChange: (value: string | null) => void;
  kind: "expense" | "income";
  onBlur: () => void;
  ref: Ref<HTMLButtonElement>;
  invalid: boolean;
};

type Refusal = { message: string; action?: ReactNode };

function needsConfirmation(error: unknown): boolean {
  return isRepeatedBill(error) || (isApiError(error) && error.code === "fiscal_note_unread");
}

function confirmationContent(refusal: unknown): NegativeBalanceContent {
  if (isApiError(refusal) && refusal.details.duplicates) return repeatedBillContent(refusal);
  return {
    title: DUPLICATAS_TEXTS.confirmTitle,
    description: errorMessage(refusal),
    confirmLabel: "Salvar assim mesmo",
    pendingLabel: "Salvando…",
  };
}

function registeredText({ kind, label, date, amount }: RegisteredBill): string {
  if (!label) return `${DUPLICATAS_TEXTS.hiddenRecord}: ${formatMoney(amount)}, de ${formatCalendarDate(date)}`;
  const typedOn = kind === "title" ? `, lançada em ${formatCalendarDate(date)}` : "";
  return `${label}: ${formatMoney(amount)}${typedOn}`;
}

function Warning({ children }: { children: ReactNode }) {
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription>{children}</AlertDescription>
    </Alert>
  );
}

function Installments({ draft }: { draft: TitleDraft }) {
  return (
    <div className="max-h-64 overflow-auto">
      <Table>
        <TableCaption className="sr-only">{DUPLICATAS_TEXTS.caption}</TableCaption>
        <TableHeader>
          <TableRow>
            <TableHead scope="col">Parcela</TableHead>
            <TableHead scope="col">Vencimento</TableHead>
            <TableHead scope="col" className="text-right">
              Valor
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {draft.installments.map((item) => (
            <TableRow key={item.number}>
              <TableCell className="tabular-nums">{item.number}</TableCell>
              <TableCell className="tabular-nums">{formatCalendarDate(item.due_on)}</TableCell>
              <TableCell className="text-right tabular-nums">
                <Money value={item.amount} />
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
        <TableFooter>
          <TableRow>
            <TableCell colSpan={2}>{DUPLICATAS_TEXTS.total}</TableCell>
            <TableCell className="text-right tabular-nums">
              <Money value={draft.total} />
            </TableCell>
          </TableRow>
          <TableRow>
            <TableCell colSpan={2}>{DUPLICATAS_TEXTS.noteTotal}</TableCell>
            <TableCell className="text-right tabular-nums">
              <Money value={draft.note_total} />
            </TableCell>
          </TableRow>
        </TableFooter>
      </Table>
    </div>
  );
}

export function DuplicatasDialog({
  invoice,
  open,
  onOpenChange,
  renderCategory,
  onChanged,
  onCreated,
}: {
  invoice: Invoice;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  renderCategory: (props: CategoryPickerProps) => ReactNode;
  onChanged: () => void;
  onCreated: () => void;
}) {
  const isOwner = useIsOwner();
  const canCreatePartner = useCan("partner:create");
  const stockItem = useCan("input_purchase:create") ? DUPLICATAS_TEXTS.stockItem : DUPLICATAS_TEXTS.stockItemAsk;
  const queryClient = useQueryClient();
  const created = useRef(false);
  const returnFocus = useReturnFocus((event) => {
    if (!created.current) return;
    created.current = false;
    event.preventDefault();
  });
  const [refusal, setRefusal] = useState<Refusal | null>(null);
  const [wasOpen, setWasOpen] = useState(open);
  const draftKey = ["fiscal-note-title-draft", invoice.id] as const;
  const draftQuery = useQuery({
    queryKey: draftKey,
    queryFn: ({ signal }) => fetchTitleDraft(invoice.id, signal),
    enabled: open,
    gcTime: 0,
  });
  const form = useForm<TitleFromNoteInput, unknown, TitleFromNoteValues>({
    resolver: zodResolver(titleFromNoteSchema),
    mode: "onTouched",
    defaultValues: { category_id: "", description: "" },
  });
  const create = useMutation({ mutationFn: createTitleFromNote });
  const focusLater = useFocusAfterSubmit(form.control);
  const repeatedBill = useNegativeBalanceConfirm({
    onBack: () => focusLater(() => form.setFocus("description")),
  });
  const draft = draftQuery.data;

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setRefusal(null);
      form.reset({ category_id: "", description: "" });
    }
  }

  const pending = create.isPending;

  function reloadDraft() {
    setRefusal(null);
    void queryClient.invalidateQueries({ queryKey: draftKey }, { throwOnError: true }).catch(sayReadError);
  }

  async function onSubmit(values: TitleFromNoteValues) {
    if (!draft) return;
    setRefusal(null);
    const body = {
      invoice_id: invoice.id,
      category_id: values.category_id,
      ...(values.description ? { description: values.description } : {}),
      draft_sha256: draft.draft_sha256,
    };
    try {
      const result = await create.mutateAsync(body).catch((refused: unknown) => {
        if (!needsConfirmation(refused)) throw refused;
        return repeatedBill.ask(
          refused,
          () => create.mutateAsync({ ...body, confirm_duplicate: true }),
          confirmationContent(refused),
        );
      });
      void queryClient.invalidateQueries({ queryKey: invoiceKeys.detail(invoice.id) });
      notify.success(result.created ? DUPLICATAS_TEXTS.created : DUPLICATAS_TEXTS.alreadyHad);
      created.current = true;
      onCreated();
      onChanged();
      onOpenChange(false);
    } catch (error) {
      if (isHandledByTheShell(error)) throw error;
      if (needsConfirmation(error)) return;
      if (isApiError(error)) {
        switch (error.code) {
          case "fiscal_note_draft_changed":
            reloadDraft();
            setRefusal({ message: DUPLICATAS_TEXTS.changed });
            return;
          case "invoice_operation_has_title":
            onChanged();
            setRefusal({ message: DUPLICATAS_TEXTS.operationHasTitle });
            return;
          case "invoice_linked_to_title":
          case "fiscal_note_without_duplicatas":
          case "partner_missing":
            setRefusal({
              message: error.code === "partner_missing" ? DUPLICATAS_TEXTS.partnerMissing : error.message,
              action: (
                <Button type="button" variant="outline" onClick={reloadDraft}>
                  {DUPLICATAS_TEXTS.refresh}
                </Button>
              ),
            });
            return;
          default:
            if (error.status < 500 && error.code !== "network_error") {
              setRefusal({ message: errorMessage(error) });
              return;
            }
        }
      }
      setRefusal({
        message: DUPLICATAS_TEXTS.unknown,
        action: (
          <Button type="button" variant="outline" onClick={reloadDraft}>
            {DUPLICATAS_TEXTS.check}
          </Button>
        ),
      });
    }
  }

  const existing = draft?.existing_title ?? null;
  const partnerMissing = Boolean(draft?.partner_missing);
  const kind: TitleKind = draft?.kind ?? "payable";
  const title = createLabel(kind);

  let body: ReactNode;
  if (draftQuery.isPending) {
    body = (
      <div role="status" aria-busy="true" className="flex flex-col gap-3">
        <span className="sr-only">Carregando…</span>
        <Skeleton className="h-6" />
        <Skeleton className="h-32" />
      </div>
    );
  } else if (!draft) {
    body = (
      <ErrorNotice message={errorMessage(draftQuery.error)}>
        <Button type="button" variant="outline" onClick={reloadDraft}>
          {DUPLICATAS_TEXTS.refresh}
        </Button>
      </ErrorNotice>
    );
  } else if (existing) {
    body = (
      <div className="flex flex-col gap-3">
        <p>
          {existing.hidden || !existing.description
            ? "Esta nota já gerou uma conta."
            : `Esta nota já gerou a conta ${shortText(existing.description)}.`}
        </p>
        {existing.id && existing.kind ? (
          <Button asChild variant="outline">
            <Link href={titleHref(existing.kind, existing.id)}>{DUPLICATAS_TEXTS.seeTitle}</Link>
          </Button>
        ) : null}
      </div>
    );
  } else {
    body = (
      <Form form={form} onSubmit={onSubmit} warnOnLeave={false} className="gap-4">
        {refusal ? <ErrorNotice message={refusal.message}>{refusal.action}</ErrorNotice> : null}
        {draft.warnings.registered.length > 0 ? (
          <Warning>
            {DUPLICATAS_TEXTS.registered}
            <ul className="my-1 list-disc pl-4">
              {draft.warnings.registered.map((bill, index) => (
                <li key={bill.id ?? index} className="break-words">
                  {registeredText(bill)}
                </li>
              ))}
            </ul>
            {DUPLICATAS_TEXTS.registeredHint}
          </Warning>
        ) : null}
        {draft.warnings.from_producer ? <Warning>{DUPLICATAS_TEXTS.fromProducer}</Warning> : null}
        {draft.warnings.file_unread ? <Warning>{DUPLICATAS_TEXTS.fileUnread}</Warning> : null}
        {draft.warnings.total_differs ? (
          <Warning>
            {"A soma das parcelas ("}
            <Money value={draft.total} />
            {") é diferente do total da nota ("}
            <Money value={draft.note_total} />
            {")."}
          </Warning>
        ) : null}
        {draft.warnings.past_due ? (
          <Warning>
            {draft.warnings.past_due.count === 1
              ? "1 parcela tem vencimento no passado."
              : `${draft.warnings.past_due.count} parcelas têm vencimento no passado.`}
          </Warning>
        ) : null}
        {partnerMissing ? (
          <Warning>
            <span className="flex flex-col items-start gap-2">
              {DUPLICATAS_TEXTS.partnerMissing}
              {isOwner || canCreatePartner ? (
                <Button asChild variant="outline" size="sm">
                  <Link href={`/parceiros/novo?nota=${invoice.id}&retorno=/fiscal/notas/${invoice.id}`}>
                    {DUPLICATAS_TEXTS.registerPartner}
                  </Link>
                </Button>
              ) : null}
            </span>
          </Warning>
        ) : null}
        <Installments draft={draft} />
        <FormField
          control={form.control}
          name="category_id"
          label={DUPLICATAS_TEXTS.category}
          render={({ field, controlProps }) =>
            renderCategory({
              id: controlProps.id,
              value: field.value || null,
              onChange: (next) => field.onChange(next ?? ""),
              onBlur: field.onBlur,
              ref: field.ref,
              kind: draft.kind === "payable" ? "expense" : "income",
              invalid: controlProps["aria-invalid"] === true,
            })
          }
        />
        <FormField
          control={form.control}
          name="description"
          label={DUPLICATAS_TEXTS.description}
          optional
          render={({ field, controlProps }) => (
            <Input {...controlProps} {...field} placeholder={draft.description} />
          )}
        />
        <p className="text-muted-foreground">
          {DUPLICATAS_TEXTS.note}
          {draft.kind === "payable" && !draft.warnings.from_producer ? ` ${stockItem}` : null}
        </p>
        <DialogFooter
          data-bottom-actions
          className="sticky bottom-0 z-10 -mx-6 mt-auto border-t bg-popover px-6 py-4 max-sm:pb-[calc(1rem+env(safe-area-inset-bottom))]"
        >
          <Button
            type="button"
            variant="outline"
            disabled={pending}
            onClick={() => onOpenChange(false)}
          >
            {DUPLICATAS_TEXTS.cancel}
          </Button>
          <SubmitButton
            pendingLabel={DUPLICATAS_TEXTS.creating}
            disabled={partnerMissing}
          >
            {title}
          </SubmitButton>
        </DialogFooter>
      </Form>
    );
  }

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!pending) onOpenChange(next);
      }}
    >
      <DialogContent
        className={cn(
          "max-sm:h-dvh max-sm:max-h-dvh max-sm:max-w-none max-sm:rounded-none sm:max-w-lg",
          draft && !existing && "scroll-pb-40 pb-0 max-sm:pb-0",
        )}
        showCloseButton={!pending}
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onEscapeKeyDown={(event) => {
          if (pending) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (pending) event.preventDefault();
        }}
      >
        <DialogHeader>
          <DialogTitle>{`${title} a partir das duplicatas`}</DialogTitle>
          <DialogDescription className="flex flex-wrap items-center gap-2">
            <span>{`Nota ${invoice.number} · ${invoice.issuer_name}`}</span>
            <NoteMarkBadges invoice={invoice} />
          </DialogDescription>
        </DialogHeader>
        {body}
        {repeatedBill.dialog}
      </DialogContent>
    </Dialog>
  );
}
