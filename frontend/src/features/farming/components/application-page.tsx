"use client";

import { useQuery } from "@tanstack/react-query";
import { Ban, CircleCheck, CircleX, TriangleAlert, type LucideIcon } from "lucide-react";
import { useRef, useState, type ReactNode, type RefObject } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Area, DateTime } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { StillWaitingNotice } from "@/components/shared/still-waiting-notice";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import {
  Table,
  TableBody,
  TableCell,
  TableFooter,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { useCan, useCanAny } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { REGISTER_MOVEMENT } from "@/lib/permissions";
import { formatArea, formatHundredths } from "@/lib/units";
import { useMediaQuery } from "@/lib/use-media-query";
import { ANOTHER_MODULE_WINDOW, useWaitWindow } from "@/lib/wait-window";

import { applicationQueryOptions, useResendApplication, type Application } from "../api/applications";
import {
  APPLICATION_STATUS_LABELS,
  OPERATION_LABELS,
  REMOVED_PRODUCT_LABEL,
  cancelRejectionText,
  isWaitingStatus,
  rejectionText,
  statusOf,
  type ApplicationListStatus,
} from "../lib/labels";
import { FARMING_PATHS, historyPath, movementPath, plantingPath, productMovementsPath } from "../lib/paths";
import {
  APPLICATION_TEXTS,
  ApplicationStatusBadge,
  CancelApplicationDialog,
  applicationTitle,
  fieldNameOf,
  hasCost,
  harvestNameOf,
  whenText,
} from "./application-parts";
import { ItemCost, ItemQuantity, doseText, pumpDoseText } from "./item-parts";

type Allowed = { cancel: boolean; register: boolean };

export const APPLICATION_PAGE_TEXTS = {
  list: "Aplicações",
  listLower: "aplicações",
  title: "Aplicação",
  about: "A aplicação",
  products: "Produtos",
  productsCaption: "Produtos da aplicação",
  fix: "Como corrigir",
  history: "Ver o histórico desta aplicação",
  resend: "Lançar de novo",
  resending: "Lançando…",
  seeMovement: "Ver o movimento",
  seeProductMovements: "Ver movimentos do produto",
  insufficientHint: "Registre a entrada do produto no estoque e lance de novo.",
  askForEntry: "Peça a quem lança no estoque a entrada do produto; depois lance de novo.",
  askForResend: "Depois da entrada do produto no estoque, quem registra aplicações pode lançar de novo.",
  nothingLeft: "Nada saiu do estoque.",
  requestedTitle: "Aguardando o estoque",
  requestedText: "Estamos tirando os produtos do estoque da fazenda. Isso leva alguns instantes.",
  postedTitle: "Lançada no estoque",
  cancelRefusedTitle: "O estoque não desfez a saída",
  cancelRefusedTail: "A aplicação continua lançada. Tente cancelar de novo.",
  rejectedTitle: "Recusada pelo estoque",
  reversingTitle: "Cancelando no estoque",
  reversingText: "Estamos devolvendo os produtos ao estoque da fazenda.",
  canceledTitle: "Cancelada",
  canceledWithExits:
    "Os produtos voltaram ao estoque da fazenda com o custo com que saíram. Esta aplicação não conta no custo do talhão.",
  canceledWithoutExits:
    "Ela foi cancelada antes de sair do estoque. Nada mudou no estoque e ela não conta no custo do talhão.",
  fixPosted: ({ cancel, register }: Allowed) =>
    `Uma aplicação não muda depois de registrada. Se algo está errado, ${
      cancel && register ? "cancele esta e registre outra" : "peça a quem pode cancelar esta e registrar outra"
    }: os produtos voltam ao estoque com o custo com que saíram.`,
  fixWaiting: ({ cancel }: Allowed) =>
    `Espere o estoque responder. Depois, se algo estiver errado, ${
      cancel ? "você poderá cancelar" : "peça a quem pode cancelar"
    }.`,
  fixRejected: ({ cancel, register }: Allowed) =>
    cancel && register
      ? "Para trocar os produtos ou as quantidades, cancele esta aplicação e registre outra. Se só faltou saldo, lance de novo depois que a entrada estiver no estoque."
      : "Para trocar os produtos ou as quantidades, peça a quem pode cancelar esta aplicação e registrar outra. Se só faltou saldo, ela pode ser lançada de novo depois que a entrada estiver no estoque.",
  fixCanceled: ({ register }: Allowed) =>
    `Esta aplicação está cancelada e não pode ser desfeita. Para repetir, ${
      register ? "registre outra" : "peça a quem pode registrar outra"
    }.`,
};

const FIX_TEXTS: Record<ApplicationListStatus, (allowed: Allowed) => string> = {
  posted: APPLICATION_PAGE_TEXTS.fixPosted,
  requested: APPLICATION_PAGE_TEXTS.fixWaiting,
  reversal_requested: APPLICATION_PAGE_TEXTS.fixWaiting,
  rejected: APPLICATION_PAGE_TEXTS.fixRejected,
  canceled: APPLICATION_PAGE_TEXTS.fixCanceled,
};

export function postedText(application: Application): string {
  return `Os produtos saíram do estoque da fazenda em ${formatCalendarDate(application.started_on)} e custaram ${formatMoney(application.cost)}. Esse custo conta no ${fieldNameOf(application)} em ${harvestNameOf(application)}.`;
}

function StatusBlock({
  variant,
  icon,
  title,
  headingRef,
  children,
}: {
  variant: "info" | "success" | "warning" | "destructive";
  icon: LucideIcon | "spinner";
  title: string;
  headingRef: RefObject<HTMLHeadingElement | null>;
  children: ReactNode;
}) {
  const Icon = icon === "spinner" ? null : icon;
  return (
    <Alert variant={variant}>
      {Icon ? <Icon aria-hidden="true" /> : <Spinner aria-hidden="true" />}
      <AlertTitle>
        <h2
          ref={headingRef}
          tabIndex={-1}
          className="text-base font-semibold focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        >
          <span className="sr-only">Situação:</span> {title}
        </h2>
      </AlertTitle>
      <AlertDescription className="flex min-w-0 flex-col items-start gap-2 wrap-anywhere">{children}</AlertDescription>
    </Alert>
  );
}

function ApplicationStatus({
  application,
  resendError,
  resending,
  onResend,
  onCancel,
  timedOut,
  onRefresh,
  headingRef,
}: {
  application: Application;
  resendError: string | null;
  resending: boolean;
  onResend: () => void;
  onCancel: () => void;
  timedOut: boolean;
  onRefresh: () => void;
  headingRef: RefObject<HTMLHeadingElement | null>;
}) {
  const canCreate = useCan("field_application:create");
  const canDelete = useCan("field_application:delete");
  const canSeeMovements = useCan("movement:read");
  const canRegister = useCanAny(REGISTER_MOVEMENT);
  const status = statusOf(application);
  const cancelButton = canDelete ? (
    <Button type="button" variant="outline" className="text-foreground max-md:w-full" onClick={onCancel}>
      {APPLICATION_TEXTS.cancel}
    </Button>
  ) : null;
  const waitingNotice = timedOut ? <StillWaitingNotice who="O estoque" onRefresh={onRefresh} /> : null;

  if (status === "requested" || status === "reversal_requested") {
    const requested = status === "requested";
    return (
      <StatusBlock
        variant="info"
        icon="spinner"
        title={requested ? APPLICATION_PAGE_TEXTS.requestedTitle : APPLICATION_PAGE_TEXTS.reversingTitle}
        headingRef={headingRef}
      >
        <p>{requested ? APPLICATION_PAGE_TEXTS.requestedText : APPLICATION_PAGE_TEXTS.reversingText}</p>
        {waitingNotice}
      </StatusBlock>
    );
  }
  if (status === "posted" && application.stock_rejection) {
    return (
      <StatusBlock
        variant="warning"
        icon={TriangleAlert}
        title={APPLICATION_PAGE_TEXTS.cancelRefusedTitle}
        headingRef={headingRef}
      >
        <p>{`${cancelRejectionText(application.stock_rejection, application.started_on)} ${APPLICATION_PAGE_TEXTS.cancelRefusedTail}`}</p>
        {cancelButton}
      </StatusBlock>
    );
  }
  if (status === "posted") {
    return (
      <StatusBlock variant="success" icon={CircleCheck} title={APPLICATION_PAGE_TEXTS.postedTitle} headingRef={headingRef}>
        <p>{postedText(application)}</p>
      </StatusBlock>
    );
  }
  if (status === "rejected") {
    const code = application.stock_rejection ?? "";
    const insufficient = resendError !== null || code === "insufficient_stock";
    return (
      <StatusBlock variant="destructive" icon={CircleX} title={APPLICATION_PAGE_TEXTS.rejectedTitle} headingRef={headingRef}>
        <p>{resendError ?? rejectionText(code, application.rejected_product_name, application.started_on)}</p>
        {insufficient ? (
          <p>
            {!canCreate
              ? APPLICATION_PAGE_TEXTS.askForResend
              : canRegister
                ? APPLICATION_PAGE_TEXTS.insufficientHint
                : APPLICATION_PAGE_TEXTS.askForEntry}
          </p>
        ) : null}
        {insufficient && canSeeMovements && application.rejected_product_id ? (
          <TextLink href={productMovementsPath(application.rejected_product_id)}>
            {APPLICATION_PAGE_TEXTS.seeProductMovements}
          </TextLink>
        ) : null}
        <p>{APPLICATION_PAGE_TEXTS.nothingLeft}</p>
        <div className="flex w-full flex-col gap-2 md:flex-row">
          {canCreate ? (
            <Button type="button" className="max-md:w-full" disabled={resending} onClick={onResend}>
              {resending ? <Spinner aria-hidden="true" data-icon="inline-start" /> : null}
              {resending ? APPLICATION_PAGE_TEXTS.resending : APPLICATION_PAGE_TEXTS.resend}
            </Button>
          ) : null}
          {cancelButton}
        </div>
      </StatusBlock>
    );
  }
  const withExits = application.items.some((item) => item.movement_id !== null);
  return (
    <StatusBlock variant="info" icon={Ban} title={APPLICATION_PAGE_TEXTS.canceledTitle} headingRef={headingRef}>
      <p>{withExits ? APPLICATION_PAGE_TEXTS.canceledWithExits : APPLICATION_PAGE_TEXTS.canceledWithoutExits}</p>
    </StatusBlock>
  );
}

function ProductName({ item }: { item: Application["items"][number] }) {
  const canSeeMovements = useCan("movement:read");
  return (
    <span className="flex flex-col items-start">
      <span>{item.product_name ?? REMOVED_PRODUCT_LABEL}</span>
      {item.movement_id && canSeeMovements ? (
        <TextLink href={movementPath(item.movement_id)} className="text-sm">
          {APPLICATION_PAGE_TEXTS.seeMovement}
        </TextLink>
      ) : null}
    </span>
  );
}

function ProductsSection({ application }: { application: Application }) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const withPump = application.area_per_pump_m2 !== null;
  const total = hasCost(application) ? application.cost : null;
  return (
    <section aria-labelledby="produtos" className="flex flex-col gap-3">
      <h2 id="produtos" className="text-lg font-semibold">
        {APPLICATION_PAGE_TEXTS.products}
      </h2>
      {isDesktop ? (
        <div className="surface overflow-clip">
          <Table>
            <caption className="sr-only">{APPLICATION_PAGE_TEXTS.productsCaption}</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="col" className="bg-muted px-3">
                  Produto
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3">
                  Dose
                </TableHead>
                {withPump ? (
                  <TableHead scope="col" className="bg-muted px-3 text-right">
                    Dose por bomba
                  </TableHead>
                ) : null}
                <TableHead scope="col" className="bg-muted px-3 text-right">
                  Quantidade
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3 text-right">
                  Custo
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {application.items.map((item, index) => (
                <TableRow key={`${item.product_id}-${index}`} className="hover:bg-transparent">
                  <TableCell className="px-3 whitespace-normal wrap-anywhere">
                    <ProductName item={item} />
                  </TableCell>
                  <TableCell className="px-3 whitespace-normal">{doseText(item)}</TableCell>
                  {withPump ? (
                    <TableCell className="px-3 text-right tabular-nums">{pumpDoseText(item)}</TableCell>
                  ) : null}
                  <TableCell className="px-3 text-right">
                    <ItemQuantity item={item} />
                  </TableCell>
                  <TableCell className="px-3 text-right">
                    <ItemCost cost={item.cost} />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
            {total !== null ? (
              <TableFooter>
                <TableRow className="hover:bg-transparent">
                  <TableHead scope="row" colSpan={withPump ? 4 : 3} className="px-3 font-semibold">
                    Total
                  </TableHead>
                  <TableCell className="px-3 text-right font-semibold">
                    <ItemCost cost={total} />
                  </TableCell>
                </TableRow>
              </TableFooter>
            ) : null}
          </Table>
        </div>
      ) : (
        <ul aria-label={APPLICATION_PAGE_TEXTS.productsCaption} className="flex flex-col gap-3">
          {application.items.map((item, index) => (
            <li key={`${item.product_id}-${index}`} className="flex flex-col gap-2 surface p-3">
              <h3 className="font-medium wrap-anywhere">
                <ProductName item={item} />
              </h3>
              <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm">
                <dt className="text-muted-foreground">Dose</dt>
                <dd className="text-right">{doseText(item)}</dd>
                {withPump ? (
                  <>
                    <dt className="text-muted-foreground">Dose por bomba</dt>
                    <dd className="text-right">{pumpDoseText(item)}</dd>
                  </>
                ) : null}
                <dt className="text-muted-foreground">Quantidade</dt>
                <dd className="text-right">
                  <ItemQuantity item={item} />
                </dd>
                <dt className="text-muted-foreground">Custo</dt>
                <dd className="text-right">
                  <ItemCost cost={item.cost} />
                </dd>
              </dl>
            </li>
          ))}
          {total !== null ? (
            <li className="flex justify-between rounded-lg bg-muted/50 p-3 font-semibold">
              <span>Total</span>
              <ItemCost cost={total} />
            </li>
          ) : null}
        </ul>
      )}
    </section>
  );
}

function FieldValue({ application }: { application: Application }) {
  const canSeeField = useCan("field:read");
  const text = [fieldNameOf(application), application.property_name].filter(Boolean).join(" · ");
  return canSeeField ? <TextLink href={plantingPath(application.planting_id)}>{text}</TextLink> : <>{text}</>;
}

function pumpsText(application: Application): string | null {
  if (application.pumps === null || application.area_per_pump_m2 === null) return null;
  return `${formatHundredths(application.pumps)} (cada uma cobre ${formatArea(application.area_per_pump_m2, "hectare")})`;
}

function Breadcrumb({ current }: { current: string }) {
  return (
    <PageBreadcrumb trail={[{ label: APPLICATION_PAGE_TEXTS.list, href: FARMING_PATHS.applications }]} current={current} />
  );
}

function ApplicationView({
  application,
  timedOut,
  onRefresh,
  onChanged,
}: {
  application: Application;
  timedOut: boolean;
  onRefresh: () => void;
  onChanged: () => void;
}) {
  const canDelete = useCan("field_application:delete");
  const canCreate = useCan("field_application:create");
  const canReadHarvests = useCan("harvest:read");
  const canReadFields = useCan("field:read");
  const canReadProducts = useCan("product:read");
  const canSeeHistory = useCan("change_record:read");
  const resend = useResendApplication();
  const statusHeading = useRef<HTMLHeadingElement>(null);
  const [canceling, setCanceling] = useState(false);
  const [resendError, setResendError] = useState<string | null>(null);
  const status = statusOf(application);
  const title = applicationTitle(application);
  const cancelable = status === "posted" || status === "rejected";
  const allowed: Allowed = {
    cancel: canDelete,
    register: canCreate && canReadHarvests && canReadFields && canReadProducts,
  };
  const pumps = pumpsText(application);

  const runResend = async () => {
    setResendError(null);
    try {
      await resend.mutateAsync(application.id);
      notify.success(APPLICATION_TEXTS.resent);
      onChanged();
    } catch (error) {
      if (isHandledByTheShell(error)) return;
      if (isApiError(error) && error.code === "insufficient_stock") {
        setResendError(error.message);
        return;
      }
      notify.error(errorMessage(error));
      if (isApiError(error) && error.code === "application_not_resendable") onChanged();
    }
  };

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-8">
      <DocumentTitle title={title} />
      <PageHeader
        className="pb-0"
        title={title}
        badges={<ApplicationStatusBadge status={application.stock_status} />}
        breadcrumb={<Breadcrumb current={`Aplicação de ${formatCalendarDate(application.started_on)}`} />}
        actions={
          canDelete && cancelable ? (
            <Button type="button" variant="outline" className="max-md:w-full" onClick={() => setCanceling(true)}>
              {APPLICATION_TEXTS.cancel}
            </Button>
          ) : null
        }
      />
      <ApplicationStatus
        application={application}
        resendError={resendError}
        resending={resend.isPending}
        onResend={() => void runResend()}
        onCancel={() => setCanceling(true)}
        timedOut={timedOut}
        onRefresh={onRefresh}
        headingRef={statusHeading}
      />
      <section aria-labelledby="a-aplicacao" className="flex flex-col gap-3">
        <h2 id="a-aplicacao" className="text-lg font-semibold">
          {APPLICATION_PAGE_TEXTS.about}
        </h2>
        <LabeledValueList>
          <LabeledValue label="Talhão" value={<FieldValue application={application} />} />
          <LabeledValue label="Safra" value={harvestNameOf(application)} />
          <LabeledValue label="Operação" value={application.operation ? OPERATION_LABELS[application.operation] : "—"} />
          <LabeledValue label="Máquina" value={application.machine_name ?? "—"} />
          <LabeledValue label="Quando" value={whenText(application)} />
          <LabeledValue label="Área aplicada" value={<Area m2={application.applied_area_m2} abbr />} />
          {pumps ? <LabeledValue label="Bombas" value={pumps} /> : null}
          <LabeledValue label="Observações" value={application.notes ?? "—"} />
          <LabeledValue label="Registrada em" value={<DateTime value={application.created_at} />} />
        </LabeledValueList>
      </section>
      <ProductsSection application={application} />
      <section aria-labelledby="como-corrigir" className="flex flex-col gap-3">
        <h2 id="como-corrigir" className="text-lg font-semibold">
          {APPLICATION_PAGE_TEXTS.fix}
        </h2>
        <p className="max-w-prose text-sm">{status ? FIX_TEXTS[status](allowed) : null}</p>
      </section>
      {canSeeHistory ? (
        <TextLink href={historyPath("application", application.id)} className="self-start">
          {APPLICATION_PAGE_TEXTS.history}
        </TextLink>
      ) : null}
      <CancelApplicationDialog
        application={canceling ? application : null}
        onClose={() => setCanceling(false)}
        onCanceled={onChanged}
      />
    </div>
  );
}

function ApplicationLoader({ id }: { id: string }) {
  const wait = useWaitWindow(ANOTHER_MODULE_WINDOW);
  const [waited, setWaited] = useState<string | null>(null);
  const application = useQuery({
    ...applicationQueryOptions(id),
    refetchInterval: wait.refetchWhile((data: Application) => isWaitingStatus(statusOf(data))),
  });
  const status = application.data ? statusOf(application.data) : null;
  if (isWaitingStatus(status) && waited === null) setWaited("");
  if (waited === "" && status && !isWaitingStatus(status)) setWaited(APPLICATION_STATUS_LABELS[status]);

  if (application.isPending) {
    return (
      <div className="mx-auto flex w-full max-w-3xl flex-col gap-8">
        <div className="flex flex-col gap-3">
          <Breadcrumb current={APPLICATION_PAGE_TEXTS.title} />
          <h1 className="text-xl font-semibold tracking-tight sm:text-2xl">{APPLICATION_PAGE_TEXTS.title}</h1>
        </div>
        <Skeleton className="h-24" />
        <Skeleton className="h-48" />
        <Skeleton className="h-24" />
      </div>
    );
  }
  if (isApiError(application.error) && application.error.status === 403) return <ForbiddenState />;
  if (isApiError(application.error) && application.error.status === 404) {
    return <NotFoundState listName={APPLICATION_PAGE_TEXTS.listLower} listHref={FARMING_PATHS.applications} />;
  }
  if (!application.data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title={APPLICATION_PAGE_TEXTS.title} breadcrumb={<Breadcrumb current={APPLICATION_PAGE_TEXTS.title} />} />
        <ErrorAlert message={errorMessage(application.error)} onRetry={() => void application.refetch()} />
      </div>
    );
  }

  const refresh = () => {
    wait.restart();
    void application.refetch();
  };

  return (
    <>
      <p role="status" className="sr-only">
        {waited ? `Situação da aplicação: ${waited}.` : ""}
      </p>
      <ApplicationView
        application={application.data}
        timedOut={wait.timedOut}
        onRefresh={refresh}
        onChanged={() => {
          setWaited(null);
          refresh();
        }}
      />
    </>
  );
}

export function ApplicationPage({ id }: { id: string }) {
  const canRead = useCan("field_application:read");
  return canRead ? <ApplicationLoader id={id} /> : <ForbiddenState />;
}
