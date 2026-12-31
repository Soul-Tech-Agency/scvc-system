"use client";

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { MoreHorizontal, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { useId, useRef, useState, type ReactNode } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { useFileDownload } from "@/components/shared/download-button";
import { ErrorAlert } from "@/components/shared/error-state";
import { DateTime, EmptyValue, Money } from "@/components/shared/formatted-values";
import {
  HomologationBadge,
  INVOICE_STATUS_BADGES,
  InvoiceStatusBadge,
} from "@/components/shared/invoice-badges";
import {
  IssueInvoiceDialog,
  type IssueInvoiceSale,
} from "@/components/shared/issue-invoice-dialog";
import { REFRESH_LABEL, StillWaitingNotice } from "@/components/shared/still-waiting-notice";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Skeleton } from "@/components/ui/skeleton";
import {
  Table,
  TableBody,
  TableCaption,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import {
  downloadInvoiceFile,
  fetchInvoices,
  fetchIssueRecipients,
  invoiceKeys,
  isHomologation,
  isUnsentAfterSaleChange,
  issueRecipientsKey,
  issueStatusOf,
  unsentNoteText,
  type Invoice,
  type InvoiceListParams,
  type InvoiceOperation,
} from "@/lib/records/invoices";
import { useMediaQuery } from "@/lib/use-media-query";
import { ANOTHER_MODULE_WINDOW, useWaitWindow } from "@/lib/wait-window";

export const OPERATION_INVOICES_TITLE = "Notas fiscais";
export const OPERATION_INVOICES_PAGE_SIZE = 100;

export const OPERATION_INVOICES_TEXTS = {
  issue: "Emitir nota fiscal",
  issueElsewhere: "Emitir para outro CNPJ",
  attach: "Anexar nota",
  notPriced: "A nota só é emitida para uma venda precificada.",
  openNote: "Abrir a nota",
  seeNote: "Ver nota",
  danfe: "Baixar DANFE (PDF)",
  sefaz: "A SEFAZ",
  outside: "Emitida fora do sistema",
  askAnother: "Emitir outra nota para esta venda?",
  issueAnother: "Emitir outra nota",
  back: "Voltar",
  linked: "Nota ligada à compra.",
} as const;

const LIST_TEXTS: Readonly<Record<InvoiceOperation, { empty: string; caption: string }>> = {
  sale: {
    empty: "Esta venda ainda não tem nota fiscal.",
    caption: "Notas fiscais desta venda",
  },
  purchase: {
    empty: "Nenhuma nota anexada a esta compra.",
    caption: "Notas fiscais desta compra",
  },
  input_purchase: {
    empty: "Nenhuma nota anexada a esta compra.",
    caption: "Notas fiscais desta compra",
  },
  freight: {
    empty: "Nenhuma nota anexada a este frete.",
    caption: "Notas fiscais deste frete",
  },
};

export type OperationInvoicesSale = Omit<IssueInvoiceSale, "id"> & {
  priced: boolean;
  primary?: boolean;
};

export type OperationInvoicesProps =
  | {
      operation: "sale";
      operationId: string;
      sale: OperationInvoicesSale;
      onSaleOutdated: () => void;
    }
  | {
      operation: Exclude<InvoiceOperation, "sale">;
      operationId: string;
      empty?: ReactNode;
      expected?: ExpectedNote | null;
    };

type ExpectedNote = { invoice_id: string; number: string };

function outsideNotesText(notes: readonly Invoice[], canRemove: boolean): string {
  const remove = canRemove ? "remova-a antes, na página dela" : "peça a quem pode remover notas que a remova antes";
  if (notes.length === 1) {
    return `Esta venda já tem a nota ${notes[0].number}, emitida fora do sistema por ${notes[0].issuer_name}. Se emitir outra, a venda fica com duas notas. Se a nota ${notes[0].number} foi cancelada na SEFAZ, ${remove}.`;
  }
  const numbers = new Intl.ListFormat("pt-BR", { type: "conjunction" }).format(notes.map((note) => note.number));
  return `Esta venda já tem as notas ${numbers}, emitidas fora do sistema. Se emitir outra, a venda fica com mais uma nota. Se alguma delas foi cancelada na SEFAZ, ${remove}.`;
}

export function settledStatusText(invoice: Invoice): string | null {
  const status = issueStatusOf(invoice);
  return status ? `Situação da nota ${invoice.number}: ${INVOICE_STATUS_BADGES[status].label}.` : null;
}

export function attachHref(operation: InvoiceOperation, operationId: string, returnPath: string): string {
  const query = new URLSearchParams({ operacao: operation, operacao_id: operationId, retorno: returnPath });
  return `/fiscal/notas/anexar?${query.toString()}`;
}

function invoiceHref(invoice: Pick<Invoice, "id">): string {
  return `/fiscal/notas/${invoice.id}`;
}

function isMissing(expected: ExpectedNote | null, notes: readonly Invoice[]): boolean {
  return expected !== null && !notes.some((note) => note.id === expected.invoice_id);
}

function ExpectedNoteNotice({
  note,
  timedOut,
  onRefresh,
}: {
  note: ExpectedNote;
  timedOut: boolean;
  onRefresh: () => void;
}) {
  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-2 text-sm">
      <p role="status" className="text-muted-foreground">
        {timedOut ? `A nota ${note.number} ainda não apareceu aqui.` : `Ligando a nota ${note.number}…`}
      </p>
      {timedOut ? (
        <>
          <Button type="button" variant="outline" size="sm" onClick={onRefresh} className="max-md:h-11">
            {REFRESH_LABEL}
          </Button>
          <Button asChild variant="outline" size="sm" className="max-md:h-11">
            <Link href={invoiceHref({ id: note.invoice_id })}>{OPERATION_INVOICES_TEXTS.openNote}</Link>
          </Button>
        </>
      ) : null}
    </div>
  );
}

function InvoiceActions({ invoice }: { invoice: Invoice }) {
  const { download, pending, status } = useFileDownload(() => downloadInvoiceFile(invoice, "pdf"));
  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button
            type="button"
            variant="ghost"
            size="icon"
            aria-label={`Ações da nota ${invoice.number}`}
            className="max-md:size-11"
          >
            <MoreHorizontal aria-hidden="true" />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" className="w-auto min-w-48">
          <DropdownMenuItem asChild className="max-md:min-h-11">
            <Link href={invoiceHref(invoice)}>{OPERATION_INVOICES_TEXTS.seeNote}</Link>
          </DropdownMenuItem>
          {issueStatusOf(invoice) === "authorized" ? (
            <DropdownMenuItem
              disabled={pending}
              className="max-md:min-h-11"
              onSelect={() => void download()}
            >
              {OPERATION_INVOICES_TEXTS.danfe}
            </DropdownMenuItem>
          ) : null}
        </DropdownMenuContent>
      </DropdownMenu>
      <span role="status" className="sr-only">
        {status}
      </span>
    </>
  );
}

function Situation({ invoice, received }: { invoice: Invoice; received: boolean }) {
  const status = issueStatusOf(invoice);
  if (!status && received) return <EmptyValue />;
  if (!status) {
    return (
      <span className="flex flex-col whitespace-normal wrap-anywhere">
        {OPERATION_INVOICES_TEXTS.outside}
        <span className="text-muted-foreground">{invoice.issuer_name}</span>
      </span>
    );
  }
  return (
    <span className="flex flex-wrap gap-1">
      <InvoiceStatusBadge status={status} />
      {isHomologation(invoice) ? <HomologationBadge /> : null}
    </span>
  );
}

function InvoiceRows({
  invoices,
  caption,
  received,
}: {
  invoices: readonly Invoice[];
  caption: string;
  received: boolean;
}) {
  const isWide = useMediaQuery("(min-width: 768px)", true);

  if (!isWide) {
    return (
      <ul aria-label={caption} className="surface flex flex-col divide-y">
        {invoices.map((invoice) => (
          <li key={invoice.id} className="flex items-start gap-2 p-3">
            <div className="flex min-w-0 flex-1 flex-col gap-1 text-sm">
              <Link href={invoiceHref(invoice)} className="font-medium underline-offset-4 hover:underline">
                {`Nota ${invoice.number}`}
              </Link>
              {received ? <span className="text-muted-foreground">{invoice.issuer_name}</span> : null}
              {received ? null : <Situation invoice={invoice} received={received} />}
              <span className="text-muted-foreground">
                <DateTime value={invoice.issued_on} format="date" /> · <Money value={invoice.total} />
              </span>
            </div>
            <InvoiceActions invoice={invoice} />
          </li>
        ))}
      </ul>
    );
  }

  return (
    <div className="surface overflow-clip">
      <Table>
        <TableCaption className="sr-only">{caption}</TableCaption>
        <TableHeader>
          <TableRow className="hover:bg-transparent">
            <TableHead scope="col">Nota</TableHead>
            {received ? <TableHead scope="col">Emitente</TableHead> : null}
            <TableHead scope="col">Situação</TableHead>
            <TableHead scope="col" className="text-right">
              Data
            </TableHead>
            <TableHead scope="col" className="text-right">
              Total
            </TableHead>
            <TableHead scope="col">
              <span className="sr-only">Ações</span>
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {invoices.map((invoice) => (
            <TableRow key={invoice.id}>
              <TableCell>
                <Link href={invoiceHref(invoice)} className="font-medium tabular-nums underline-offset-4 hover:underline">
                  {invoice.number}
                </Link>
              </TableCell>
              {received ? <TableCell>{invoice.issuer_name}</TableCell> : null}
              <TableCell>
                <Situation invoice={invoice} received={received} />
              </TableCell>
              <TableCell className="text-right">
                <DateTime value={invoice.issued_on} format="date" />
              </TableCell>
              <TableCell className="text-right">
                <Money value={invoice.total} />
              </TableCell>
              <TableCell className="w-12 text-right">
                <InvoiceActions invoice={invoice} />
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </div>
  );
}

export function OperationInvoices(props: OperationInvoicesProps) {
  const { operation, operationId } = props;
  const isSale = operation === "sale";
  const queryClient = useQueryClient();
  const pathname = usePathname();
  const canRead = useCan("invoice:read");
  const canCreate = useCan("invoice:create");
  const canRemove = useCan("invoice:delete");
  const headingId = useId();
  const reasonId = useId();
  const heading = useRef<HTMLHeadingElement>(null);
  const issueButton = useRef<HTMLButtonElement>(null);
  const [issuing, setIssuing] = useState(false);
  const [asking, setAsking] = useState(false);
  const wantsAnother = useRef(false);
  const [announcement, setAnnouncement] = useState("");
  const wait = useWaitWindow(ANOTHER_MODULE_WINDOW);
  const expected = (props.operation === "sale" ? null : props.expected) ?? null;
  const params: InvoiceListParams = {
    operation,
    operation_id: operationId,
    direction: isSale ? undefined : "received",
    per_page: OPERATION_INVOICES_PAGE_SIZE,
  };
  const list = useQuery({
    queryKey: invoiceKeys.list(params),
    queryFn: ({ signal }) => fetchInvoices(params, signal),
    enabled: canRead,
    refetchInterval: wait.refetchWhile(
      (page: { data: Invoice[] }) =>
        isMissing(expected, page.data) || page.data.some((invoice) => issueStatusOf(invoice) === "processing"),
    ),
  });
  const invoices = list.data?.data;
  const processing = invoices?.filter((invoice) => issueStatusOf(invoice) === "processing") ?? [];
  const [watched, setWatched] = useState<readonly string[]>([]);
  const processingIds = processing.map((invoice) => invoice.id);
  if (invoices && processingIds.join() !== watched.join()) {
    const settled = invoices.find(
      (invoice) => watched.includes(invoice.id) && !processingIds.includes(invoice.id),
    );
    setWatched(processingIds);
    if (settled) setAnnouncement(settledStatusText(settled) ?? "");
  }
  const linking = invoices !== undefined && isMissing(expected, invoices);
  const [wasLinking, setWasLinking] = useState(false);
  if (linking !== wasLinking) {
    setWasLinking(linking);
    if (!linking && expected) setAnnouncement(OPERATION_INVOICES_TEXTS.linked);
  }

  const sale = props.operation === "sale" ? props.sale : null;
  const statuses = invoices?.map(issueStatusOf) ?? [];
  const blocking = statuses.some((status) => status === "processing" || status === "authorized");
  const rejected = blocking ? undefined : invoices?.find((invoice) => issueStatusOf(invoice) === "rejected");
  const recipients = useQuery({
    queryKey: issueRecipientsKey(operationId),
    queryFn: ({ signal }) => fetchIssueRecipients(operationId, signal),
    enabled: canCreate && sale?.priced === true && rejected !== undefined,
  });
  const showElsewhere =
    canCreate && sale?.priced === true && rejected !== undefined && (recipients.data?.length ?? 0) > 1;

  if (!canRead && !canCreate) return null;

  const refresh = () => {
    void queryClient.invalidateQueries({ queryKey: invoiceKeys.list(params) });
  };

  const outside = invoices?.filter((invoice) => invoice.direction === "received") ?? [];
  const texts = LIST_TEXTS[operation];
  const empty = props.operation === "sale" || props.empty === undefined ? texts.empty : props.empty;
  const showIssue =
    sale !== null && canCreate && (!canRead || (invoices !== undefined && !blocking && !rejected));
  const issueDisabled = sale !== null && !sale.priced;
  const showAttach = canCreate && (!isSale || !canRead || !list.isPending);
  const noNotes = canRead && invoices?.length === 0 && !linking;
  const hint = showIssue && issueDisabled ? OPERATION_INVOICES_TEXTS.notPriced : noNotes ? empty : null;

  const startIssue = () => (outside.length > 0 ? setAsking(true) : setIssuing(true));

  const focusHeading = (event: Event) => {
    if (issueButton.current?.isConnected) return;
    event.preventDefault();
    heading.current?.focus();
  };

  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-3">
      <h2 id={headingId} ref={heading} tabIndex={-1} className="text-lg font-semibold outline-none">
        {OPERATION_INVOICES_TITLE}
      </h2>
      {canRead ? (
        list.isPending ? (
          <div aria-busy="true" className="flex flex-col gap-2">
            <span className="sr-only">Carregando…</span>
            <Skeleton className="h-10 w-full" />
            <Skeleton className="h-10 w-full" />
          </div>
        ) : list.isError ? (
          <ErrorAlert message={errorMessage(list.error)} onRetry={() => void list.refetch()} />
        ) : invoices && invoices.length > 0 ? (
          <InvoiceRows
            invoices={invoices}
            caption={texts.caption}
            received={!isSale}
          />
        ) : null
      ) : null}
      {linking && expected ? (
        <ExpectedNoteNotice
          note={expected}
          timedOut={wait.timedOut}
          onRefresh={() => {
            wait.restart();
            void list.refetch();
          }}
        />
      ) : null}
      {wait.timedOut && processing.length > 0 ? (
        <StillWaitingNotice
          who={OPERATION_INVOICES_TEXTS.sefaz}
          onRefresh={() => {
            wait.restart();
            void list.refetch();
          }}
        />
      ) : null}
      {rejected ? (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>
              {isUnsentAfterSaleChange(rejected)
                ? unsentNoteText(rejected.number)
                : `A nota ${rejected.number} foi rejeitada pela SEFAZ. Corrija o que ela apontou e reenvie a mesma nota.`}
            </p>
            <div className="flex flex-wrap gap-2">
              <Button asChild variant="outline" size="sm" className="text-foreground max-md:h-11">
                <Link href={invoiceHref(rejected)}>{OPERATION_INVOICES_TEXTS.openNote}</Link>
              </Button>
              {showElsewhere ? (
                <Button
                  ref={issueButton}
                  type="button"
                  variant="outline"
                  size="sm"
                  onClick={startIssue}
                  className="text-foreground max-md:h-11"
                >
                  {OPERATION_INVOICES_TEXTS.issueElsewhere}
                </Button>
              ) : null}
            </div>
          </AlertDescription>
        </Alert>
      ) : null}
      {showIssue || showAttach || hint ? (
        <div className="flex flex-col gap-2 md:flex-row md:items-center md:justify-end">
          {hint ? (
            <p id={reasonId} className="text-sm text-muted-foreground md:mr-auto">
              {hint}
            </p>
          ) : null}
          {sale && showIssue ? (
            <Button
              ref={issueButton}
              type="button"
              variant={sale.primary && outside.length === 0 ? "default" : "outline"}
              disabled={issueDisabled}
              aria-describedby={issueDisabled ? reasonId : undefined}
              onClick={startIssue}
              className="max-md:w-full"
            >
              {OPERATION_INVOICES_TEXTS.issue}
            </Button>
          ) : null}
          {showAttach ? (
            <Button asChild variant="outline" className="max-md:w-full">
              <Link href={attachHref(operation, operationId, pathname)}>
                {OPERATION_INVOICES_TEXTS.attach}
              </Link>
            </Button>
          ) : null}
        </div>
      ) : null}
      <p role="status" className="sr-only">
        {announcement}
      </p>
      {sale ? (
        <ConfirmDialog
          open={asking}
          onOpenChange={setAsking}
          title={OPERATION_INVOICES_TEXTS.askAnother}
          description={outsideNotesText(outside, canRemove)}
          confirmLabel={OPERATION_INVOICES_TEXTS.issueAnother}
          cancelLabel={OPERATION_INVOICES_TEXTS.back}
          variant="default"
          onConfirm={() => {
            wantsAnother.current = true;
          }}
          onCloseAutoFocus={() => {
            if (!wantsAnother.current) return;
            wantsAnother.current = false;
            setIssuing(true);
          }}
        />
      ) : null}
      {sale && props.operation === "sale" ? (
        <IssueInvoiceDialog
          open={issuing}
          onOpenChange={setIssuing}
          sale={{ ...sale, id: operationId }}
          secondNoteConfirmed={outside.length > 0}
          choosesRecipient={showElsewhere}
          rejectedDocument={rejected?.recipient_document}
          onIssued={(invoice) => {
            queryClient.setQueryData(invoiceKeys.list(params), (page: typeof list.data) =>
              page ? { ...page, data: [invoice, ...page.data.filter((item) => item.id !== invoice.id)] } : page,
            );
            if (issueStatusOf(invoice) === "authorized") {
              setAnnouncement(settledStatusText(invoice) ?? "");
            }
            refresh();
          }}
          onCheckNotes={refresh}
          onSaleOutdated={props.onSaleOutdated}
          onCloseAutoFocus={focusHeading}
        />
      ) : null}
    </section>
  );
}
