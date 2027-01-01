"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleAlert, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useEffect, useEffectEvent, useId, useState, type ReactNode } from "react";
import { useForm, useWatch } from "react-hook-form";
import { z } from "zod";

import { FieldLabelText } from "@/components/shared/form-field";
import { RefusalMessage, useInvoiceRefusalFix } from "@/components/shared/invoice-refusal-fix";
import {
  IssueVehicles,
  VEHICLE_TEXTS,
  missingUfsText,
  vehicleFieldId,
  vehicleRows,
} from "@/components/shared/issue-vehicles";
import { PendingButton } from "@/components/shared/pending-button";
import { RadioField, type RadioFieldOption } from "@/components/shared/radio-field";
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
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { formatDocument } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import {
  FISCAL_PROFILE_STALE_TIME,
  fetchFiscalProfile,
  fiscalProfileKeys,
} from "@/lib/records/fiscal-profile";
import {
  SALE_CHANGED_CODE,
  fetchIssueRecipients,
  invoiceKeys,
  isUnsentAfterSaleChange,
  issueInvoice,
  issuePreviewKey,
  issueRecipientsKey,
  issueStatusOf,
  previewIssue,
  unsentNoteText,
  type Invoice,
  type IssueInvoiceBody,
  type IssueRecipient,
} from "@/lib/records/invoices";
import { TICKETS_PATH } from "@/lib/routes";
import { useReturnFocus } from "@/lib/use-return-focus";

export const ISSUE_TEXTS = {
  title: "Emitir nota fiscal",
  field: "Informações adicionais",
  helper: "Saem no corpo da nota, junto com o texto legal da regra fiscal.",
  rule: "O sistema escolhe a regra fiscal pelo tipo do cliente e pelo destino da venda. Você não precisa escolher.",
  bases: "As bases de cálculo do PIS, da COFINS, do IBS e da CBS ainda precisam ser confirmadas pelo contador.",
  homologation: "Ambiente de homologação: a nota é de teste e não tem valor fiscal.",
  submit: "Emitir nota",
  pending: "Enviando para a SEFAZ…",
  sending: "Enviando a nota para a SEFAZ.",
  cancel: "Cancelar",
  authorizedToast: "Nota autorizada.",
  processingToast: "Nota enviada. Aguardando a SEFAZ.",
  unknown: "Não sabemos se a nota foi enviada. Confira as notas desta venda antes de tentar de novo.",
  checkNotes: "Conferir as notas",
  retry: "Tente de novo.",
  saleChanged: "Confira a venda e emita de novo. O que você digitou foi mantido.",
  close: "Fechar",
  seeNote: "Ver nota",
  another: "Emitir outra nota",
  recipient: "CNPJ do comprador",
  chooseRecipient: "Escolha o CNPJ do comprador para esta nota.",
  unnamed: "Sem nome",
  withoutAddress: "Falta endereço",
  rejectedRecipient: "CNPJ da nota rejeitada",
  recipientsError: "Não foi possível carregar os CNPJs do comprador.",
  recipientsRetry: "Tentar de novo",
} as const;

export const ADDITIONAL_INFO_MAX_LENGTH = 5_000;

const SECOND_NOTE_CODE = "sale_has_outside_note";

const RECIPIENT_REQUIRED_CODE = "recipient_document_required";
const RECIPIENT_FIELD = "recipient_document_id";
const RECIPIENTS_BEFORE_SCROLL = 6;

const issueInvoiceSchema = z.object({ additional_info: z.string(), recipient: z.string() });

const EMPTY_VALUES = { additional_info: "", recipient: "" };

type IssueInvoiceValues = z.infer<typeof issueInvoiceSchema>;

export type IssueInvoiceSale = {
  id: string;
  buyerId: string | null;
  buyerName: string | null;
  ticketId: string | null;
  productName: string | null;
  quantityText: string;
  fromTicket: boolean;
};

type Refusal = { message: string; extra: ReactNode; code?: string };

type Result = { invoice: Invoice; status: "rejected" | "denied" };

function describeSale(sale: IssueInvoiceSale): string {
  const product = sale.productName ? ` de ${sale.productName}` : "";
  const buyer = sale.buyerName ? ` para ${sale.buyerName}` : "";
  return `Venda de ${sale.quantityText}${product}${buyer}.`;
}

function recipientOption(
  { id, unit_name, document, missing }: IssueRecipient,
  rejectedDocument: string | null,
): RadioFieldOption {
  const details = [
    formatDocument(document),
    document === rejectedDocument ? ISSUE_TEXTS.rejectedRecipient : null,
    missing.includes("address") ? ISSUE_TEXTS.withoutAddress : null,
  ];
  return {
    value: id,
    label: unit_name ?? ISSUE_TEXTS.unnamed,
    description: details.filter(Boolean).join(" · "),
  };
}

function withoutDocumentText(buyerName: string | null): string {
  return `Não é possível emitir NF-e: o destinatário${buyerName ? ` ${buyerName}` : ""} está sem CPF/CNPJ.`;
}

function latestAnswer(invoice: Invoice): string | null {
  const answers = invoice.issue?.answers ?? [];
  const last = answers[answers.length - 1];
  return last ? `${last.code} · ${last.message}` : null;
}

function ResultView({
  result,
  onClose,
}: {
  result: Result;
  onClose: () => void;
}) {
  const { invoice, status } = result;
  const unsent = isUnsentAfterSaleChange(invoice);
  const answer = unsent ? null : latestAnswer(invoice);
  return (
    <>
      <DialogHeader>
        <DialogTitle tabIndex={-1} data-result-title="" className="outline-none">
          {unsent
            ? "A nota não foi enviada"
            : status === "denied"
              ? "A SEFAZ denegou a nota"
              : "A SEFAZ rejeitou a nota"}
        </DialogTitle>
        <DialogDescription>{`A nota ${invoice.number} foi criada, mas não foi ${unsent ? "enviada" : "autorizada"}.`}</DialogDescription>
      </DialogHeader>
      {answer ? <p className="font-medium">{answer}</p> : null}
      <p>
        {unsent
          ? unsentNoteText(invoice.number)
          : status === "denied"
            ? `Esta nota não pode ser enviada de novo, e o número ${invoice.number} não volta. Fale com o seu contador.`
            : `O número ${invoice.number} continua reservado para esta nota. Corrija o que a SEFAZ apontou e reenvie.`}
      </p>
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose}>
          {ISSUE_TEXTS.close}
        </Button>
        <Button asChild>
          <Link href={`/fiscal/notas/${invoice.id}`}>{ISSUE_TEXTS.seeNote}</Link>
        </Button>
      </DialogFooter>
    </>
  );
}

export type IssueInvoiceDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  sale: IssueInvoiceSale;
  secondNoteConfirmed: boolean;
  choosesRecipient?: boolean;
  rejectedDocument?: string | null;
  onIssued: (invoice: Invoice) => void;
  onCheckNotes: () => void;
  onSaleOutdated: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function IssueInvoiceDialog({
  open,
  onOpenChange,
  sale,
  secondNoteConfirmed,
  choosesRecipient = false,
  rejectedDocument = null,
  onIssued,
  onCheckNotes,
  onSaleOutdated,
  onCloseAutoFocus,
}: IssueInvoiceDialogProps) {
  const queryClient = useQueryClient();
  const isOwner = useIsOwner();
  const canCorrectTicket = useCan("ticket:update");
  const refusalFix = useInvoiceRefusalFix({ id: sale.buyerId, name: sale.buyerName, ticketId: sale.ticketId });
  const fieldId = useId();
  const helperId = `${fieldId}-helper`;
  const [refusal, setRefusal] = useState<Refusal | null>(null);
  const [result, setResult] = useState<Result | null>(null);
  const [ufs, setUfs] = useState<Readonly<Record<string, string>>>({});
  const [showUfErrors, setShowUfErrors] = useState(false);
  const [secondNote, setSecondNote] = useState(secondNoteConfirmed);
  const [asksRecipient, setAsksRecipient] = useState(choosesRecipient);
  const [focusesRecipient, setFocusesRecipient] = useState(choosesRecipient);
  const [wasOpen, setWasOpen] = useState(open);
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const form = useForm<IssueInvoiceValues>({
    resolver: zodResolver(issueInvoiceSchema),
    defaultValues: EMPTY_VALUES,
  });
  const additionalInfo = form.register("additional_info");
  const recipient = useWatch({ control: form.control, name: "recipient" });

  const profile = useQuery({
    queryKey: fiscalProfileKeys.detail(),
    queryFn: ({ signal }) => fetchFiscalProfile({ signal }),
    staleTime: FISCAL_PROFILE_STALE_TIME,
    retry: false,
    enabled: open && isOwner,
  });

  const preview = useQuery({
    queryKey: issuePreviewKey(sale.id, secondNote, recipient),
    queryFn: ({ signal }) => previewIssue(sale.id, secondNote, recipient, signal),
    staleTime: 0,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
    retry: false,
    enabled: open && sale.fromTicket && (!asksRecipient || recipient !== ""),
  });
  const previewCode = isApiError(preview.error) ? preview.error.code : "";
  const goneRecipient =
    isApiError(preview.error) && preview.error.field === RECIPIENT_FIELD && preview.error.status === 404
      ? preview.error.message
      : null;

  const recipients = useQuery({
    queryKey: issueRecipientsKey(sale.id),
    queryFn: ({ signal }) => fetchIssueRecipients(sale.id, signal),
    staleTime: 0,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
    enabled: open && asksRecipient,
  });
  const documents = recipients.data ?? [];

  const chooseAgain = (message: string) => {
    form.setValue("recipient", "");
    form.setError("recipient", { type: "gone", message });
    void queryClient.invalidateQueries({ queryKey: issueRecipientsKey(sale.id) });
  };

  const leaveGoneRecipient = useEffectEvent(chooseAgain);
  useEffect(() => {
    if (goneRecipient) leaveGoneRecipient(goneRecipient);
  }, [goneRecipient]);

  const issue = useMutation({
    mutationFn: (body: IssueInvoiceBody) => issueInvoice(body),
    onSettled: () => queryClient.invalidateQueries({ queryKey: invoiceKeys.all }),
  });

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setRefusal(null);
      setResult(null);
      setUfs({});
      setShowUfErrors(false);
      setSecondNote(secondNoteConfirmed);
      setAsksRecipient(choosesRecipient);
      setFocusesRecipient(choosesRecipient);
      form.reset(EMPTY_VALUES);
    }
  }
  if (open && !asksRecipient && previewCode === RECIPIENT_REQUIRED_CODE) setAsksRecipient(true);
  if (open && goneRecipient && !focusesRecipient) setFocusesRecipient(true);

  const sending = issue.isPending;
  const recipientReady = focusesRecipient && !sending && !recipients.isFetching && documents.length > 0;
  useEffect(() => {
    if (recipientReady) form.setFocus("recipient");
  }, [recipientReady, form]);

  const platesLoading = sale.fromTicket && preview.isFetching;
  const platesReady = !sale.fromTicket || (preview.isSuccess && !preview.isFetching);
  const rows = sale.fromTicket && platesReady ? vehicleRows(preview.data?.vehicles ?? [], ufs) : [];
  const missingUfs = rows.filter((row) => row.chosen === "").length;
  const noRecipient = recipients.isSuccess && documents.length === 0 ? withoutDocumentText(sale.buyerName) : null;
  const needsChoice = asksRecipient && recipient === "";
  const canSubmit = needsChoice ? documents.length > 0 : platesReady;

  const changeOpen = (next: boolean) => {
    if (sending) return;
    onOpenChange(next);
  };

  const closeAnd = (action: () => void) => {
    action();
    onOpenChange(false);
  };

  const refusalFor = (code: string, message: string): Refusal => {
    switch (code) {
      case "sale_not_priced":
        return {
          message,
          extra: (
            <Button
              type="button"
              variant="outline"
              size="sm"
              className="text-foreground max-sm:h-11"
              onClick={() => closeAnd(onSaleOutdated)}
            >
              Atualizar a venda
            </Button>
          ),
        };
      case "sale_already_invoiced":
        return {
          message,
          extra: (
            <Button
              type="button"
              variant="outline"
              size="sm"
              className="text-foreground max-sm:h-11"
              onClick={() => closeAnd(onCheckNotes)}
            >
              Ver a nota
            </Button>
          ),
        };
      case SECOND_NOTE_CODE:
        return {
          message,
          extra: (
            <Button
              type="button"
              variant="outline"
              size="sm"
              className="text-foreground max-sm:h-11"
              onClick={() => {
                setRefusal(null);
                setSecondNote(true);
                form.setFocus("additional_info");
              }}
            >
              {ISSUE_TEXTS.another}
            </Button>
          ),
        };
      case "vehicle_plate_invalid":
        return {
          message,
          extra:
            canCorrectTicket && sale.ticketId ? (
              <Link href={`${TICKETS_PATH}/${sale.ticketId}/corrigir`} className="font-medium">
                {VEHICLE_TEXTS.fixTicket}
              </Link>
            ) : (
              <p>{VEHICLE_TEXTS.askTicket}</p>
            ),
        };
      default:
        return { message, code, extra: refusalFix(code, message) };
    }
  };

  const submit = form.handleSubmit(async ({ additional_info }) => {
    if (sending || !canSubmit) return;
    setRefusal(null);
    if (needsChoice) {
      form.setError("recipient", { type: "required", message: ISSUE_TEXTS.chooseRecipient }, { shouldFocus: true });
      return;
    }
    if (missingUfs > 0) {
      setShowUfErrors(true);
      const first = rows.findIndex((row) => row.chosen === "");
      document.getElementById(vehicleFieldId(fieldId, first))?.focus();
      return;
    }
    setFocusesRecipient(false);
    try {
      const invoice = await issue.mutateAsync({
        sale_id: sale.id,
        ...(recipient ? { recipient_document_id: recipient } : {}),
        additional_info: additional_info.trim() === "" ? null : additional_info,
        ...(rows.length > 0 ? { vehicles: rows.map((row) => ({ plate: row.plate, uf: row.chosen })) } : {}),
        ...(secondNote ? { confirm_second_note: true } : {}),
      });
      const status = issueStatusOf(invoice);
      if (status === "rejected" || status === "denied") {
        setResult({ invoice, status });
        onIssued(invoice);
        window.setTimeout(() => {
          document.querySelector<HTMLElement>("[data-result-title]")?.focus();
        }, 0);
        return;
      }
      notify.success(status === "authorized" ? ISSUE_TEXTS.authorizedToast : ISSUE_TEXTS.processingToast);
      onIssued(invoice);
      onOpenChange(false);
    } catch (error) {
      if (isHandledByTheShell(error)) return;
      if (!isApiError(error)) {
        notify.error(errorMessage(error));
        return;
      }
      if (error.status === 0 || error.status === 502 || error.status === 503 || error.status === 504) {
        setRefusal({
          message: ISSUE_TEXTS.unknown,
          extra: (
            <Button
              type="button"
              variant="outline"
              size="sm"
              className="text-foreground max-sm:h-11"
              onClick={() => closeAnd(onCheckNotes)}
            >
              {ISSUE_TEXTS.checkNotes}
            </Button>
          ),
        });
        return;
      }
      if (error.status === 403) {
        notify.error(error.message);
        refreshPermissionsOnForbidden(queryClient, error);
        onOpenChange(false);
        return;
      }
      if (error.status === 404 && error.field === RECIPIENT_FIELD) {
        chooseAgain(error.message);
        setFocusesRecipient(true);
        return;
      }
      if (error.status === 404) {
        setRefusal({
          message: error.message,
          extra: (
            <Button
              type="button"
              variant="outline"
              size="sm"
              className="text-foreground max-sm:h-11"
              onClick={() => closeAnd(onCheckNotes)}
            >
              {ISSUE_TEXTS.checkNotes}
            </Button>
          ),
        });
        return;
      }
      if (error.status === 409 && error.code === "conflict") {
        setRefusal({ message: error.message, extra: <p>{ISSUE_TEXTS.retry}</p> });
        return;
      }
      if (error.status === 409 && error.code === SALE_CHANGED_CODE) {
        onSaleOutdated();
        setRefusal({ message: error.message, extra: <p>{ISSUE_TEXTS.saleChanged}</p> });
        return;
      }
      if (error.status === 422) {
        setRefusal(refusalFor(error.code, error.message));
        if (error.code === RECIPIENT_REQUIRED_CODE) {
          setAsksRecipient(true);
          setFocusesRecipient(true);
        }
        if (error.code === "vehicle_uf_missing") {
          setShowUfErrors(true);
          void preview.refetch();
        }
        if (error.code === "nfe_not_buildable" && error.message.includes("informações adicionais")) {
          form.setFocus("additional_info");
        }
        return;
      }
      notify.error(error.message);
    }
  });

  const homologation = isOwner && profile.data?.environment === "homologation";
  const previewRefusal =
    sale.fromTicket && preview.isError && !preview.isFetching && !needsChoice && !goneRecipient
      ? refusalFor(previewCode, errorMessage(preview.error))
      : null;

  return (
    <Dialog open={open} onOpenChange={changeOpen}>
      <DialogContent
        showCloseButton={!sending}
        className="sm:max-w-lg"
        onEscapeKeyDown={(event) => {
          if (sending) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (sending) event.preventDefault();
        }}
        onOpenAutoFocus={(event) => {
          returnFocus.onOpenAutoFocus();
          event.preventDefault();
          if (!choosesRecipient) form.setFocus("additional_info");
          else if (event.currentTarget instanceof HTMLElement) event.currentTarget.focus();
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        {result ? (
          <ResultView result={result} onClose={() => onOpenChange(false)} />
        ) : (
          <form
            noValidate
            onSubmit={(event) => void submit(event)}
            className="flex flex-col gap-6"
          >
            <DialogHeader>
              <DialogTitle>{ISSUE_TEXTS.title}</DialogTitle>
              <DialogDescription>{describeSale(sale)}</DialogDescription>
            </DialogHeader>
            {refusal ? (
              <Alert variant="destructive" role="alert">
                <CircleAlert aria-hidden="true" />
                <AlertDescription className="flex flex-col items-start gap-2">
                  <RefusalMessage code={refusal.code ?? ""} message={refusal.message} />
                  {refusal.extra}
                </AlertDescription>
              </Alert>
            ) : null}
            {homologation ? (
              <Alert variant="warning" role="status">
                <TriangleAlert aria-hidden="true" />
                <AlertDescription>{ISSUE_TEXTS.homologation}</AlertDescription>
              </Alert>
            ) : null}
            <fieldset disabled={sending} className="flex flex-col gap-4">
              {asksRecipient && documents.length > 0 ? (
                <RadioField
                  control={form.control}
                  name="recipient"
                  legend={ISSUE_TEXTS.recipient}
                  options={documents.map((item) => recipientOption(item, rejectedDocument))}
                  onValueChange={() => {
                    form.clearErrors("recipient");
                    setFocusesRecipient(false);
                    setRefusal(null);
                  }}
                  className={documents.length > RECIPIENTS_BEFORE_SCROLL ? "max-h-96 overflow-y-auto p-1" : undefined}
                />
              ) : asksRecipient && recipients.isFetching ? (
                <div role="status">
                  <span className="sr-only">Carregando…</span>
                  <Skeleton className="h-20 w-full" />
                </div>
              ) : asksRecipient ? (
                <Alert variant="destructive" role="alert">
                  <CircleAlert aria-hidden="true" />
                  <AlertDescription className="flex flex-col items-start gap-2">
                    <p>{noRecipient ?? ISSUE_TEXTS.recipientsError}</p>
                    {noRecipient ? refusalFix("recipient_incomplete", noRecipient) : null}
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      className="text-foreground max-sm:h-11"
                      onClick={() => void recipients.refetch()}
                    >
                      {ISSUE_TEXTS.recipientsRetry}
                    </Button>
                  </AlertDescription>
                </Alert>
              ) : null}
              <Field>
                <FieldLabel htmlFor={fieldId}>
                  <FieldLabelText label={ISSUE_TEXTS.field} optional />
                </FieldLabel>
                <Textarea
                  {...additionalInfo}
                  id={fieldId}
                  rows={3}
                  autoComplete="off"
                  maxLength={ADDITIONAL_INFO_MAX_LENGTH}
                  aria-describedby={helperId}
                  onFocus={() => setFocusesRecipient(false)}
                />
                <FieldDescription id={helperId}>{ISSUE_TEXTS.helper}</FieldDescription>
              </Field>
              {platesLoading ? (
                <div role="status">
                  <span className="sr-only">{VEHICLE_TEXTS.loading}</span>
                  <Skeleton className="h-10 w-full" />
                </div>
              ) : null}
              {previewRefusal ? (
                <Alert variant="destructive" role="alert">
                  <CircleAlert aria-hidden="true" />
                  <AlertDescription className="flex flex-col items-start gap-2">
                    <RefusalMessage code={previewCode} message={previewRefusal.message} />
                    {previewRefusal.extra}
                    {previewCode === "vehicle_plate_invalid" || previewCode === SECOND_NOTE_CODE ? null : (
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="text-foreground max-sm:h-11"
                        onClick={() => void preview.refetch()}
                      >
                        {VEHICLE_TEXTS.retry}
                      </Button>
                    )}
                  </AlertDescription>
                </Alert>
              ) : null}
              {rows.length > 0 ? (
                <IssueVehicles
                  idPrefix={fieldId}
                  rows={rows}
                  choices={ufs}
                  showErrors={showUfErrors}
                  onChoose={(plate, uf) => setUfs((current) => ({ ...current, [plate]: uf }))}
                />
              ) : null}
              <p className="text-sm text-muted-foreground">{ISSUE_TEXTS.rule}</p>
              <p className="text-sm text-muted-foreground">{ISSUE_TEXTS.bases}</p>
            </fieldset>
            <p aria-live="polite" className="sr-only">
              {sending
                ? ISSUE_TEXTS.sending
                : needsChoice && documents.length > 0 && !recipients.isFetching && !refusal
                  ? ISSUE_TEXTS.chooseRecipient
                  : showUfErrors && missingUfs > 0
                    ? missingUfsText(missingUfs)
                    : ""}
            </p>
            <DialogFooter>
              <Button
                type="button"
                variant="outline"
                disabled={sending}
                onClick={() => onOpenChange(false)}
              >
                {ISSUE_TEXTS.cancel}
              </Button>
              <PendingButton
                type="submit"
                pending={sending}
                disabled={!canSubmit}
                pendingLabel={ISSUE_TEXTS.pending}
              >
                {ISSUE_TEXTS.submit}
              </PendingButton>
            </DialogFooter>
          </form>
        )}
      </DialogContent>
    </Dialog>
  );
}
