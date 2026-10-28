"use client";

import type { ReactNode } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, EmptyValue } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { useMe } from "@/lib/account/queries";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { deviceName } from "@/lib/user-agent";

import { useRequestRecord } from "../api/request-records";
import type { RequestRecord } from "../api/types";
import {
  REQUEST_RECORDS_PATH,
  REQUEST_RECORDS_TITLE,
  changeRecordsHref,
} from "../lib/audit-params";
import { methodType, methodWord, paramPairs, requestTitle, statusText } from "../lib/request-labels";
import { ActorName } from "./actor-name";
import { AssistantDetail } from "./assistant-detail";
import { Anonymized } from "./anonymized";
import { Duration, RequestStatusBadge } from "./request-parts";
import { TextLink } from "@/components/shared/text-link";

const TRAIL = [{ label: REQUEST_RECORDS_TITLE, href: REQUEST_RECORDS_PATH }] as const;
const PAGE_TITLE = "Requisição";

function Section({ id, title, children }: { id: string; title: string; children: ReactNode }) {
  return (
    <section aria-labelledby={id} className="flex flex-col gap-4">
      <h2 id={id} className="text-lg font-semibold tracking-tight">
        {title}
      </h2>
      {children}
    </section>
  );
}

function Params({ params }: { params: unknown }) {
  const pairs = paramPairs(params);
  if (pairs.length === 0) return <EmptyValue />;
  return (
    <span className="flex flex-col sm:block">
      {pairs.map((pair, index) => (
        <span key={pair.key} className="break-words">
          {index > 0 ? (
            <span aria-hidden="true" className="max-sm:hidden">
              {" · "}
            </span>
          ) : null}
          <span className={pair.known ? undefined : "text-muted-foreground"}>{pair.label}</span>
          {`: ${pair.value}`}
        </span>
      ))}
    </span>
  );
}

function Device({ record }: { record: RequestRecord }) {
  if (record.anonymized_at) return <Anonymized />;
  return <span title={record.user_agent ?? undefined}>{deviceName(record.user_agent)}</span>;
}

function Ip({ record }: { record: RequestRecord }) {
  if (record.anonymized_at) return <Anonymized />;
  return record.ip ? <span className="tabular-nums">{record.ip}</span> : <EmptyValue />;
}

function DetailSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-4">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-8 w-64 max-w-full" />
      {Array.from({ length: 6 }, (_, index) => (
        <Skeleton key={index} className="h-6" />
      ))}
    </div>
  );
}

function RequestRecordDetail({ id }: { id: string }) {
  const meId = useMe().data?.id ?? null;
  const canReadChanges = useCan("change_record:read");
  const record = useRequestRecord(id);

  if (record.isPending) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <div className="pb-3">
          <PageBreadcrumb trail={TRAIL} current={PAGE_TITLE} />
        </div>
        <DetailSkeleton />
      </div>
    );
  }
  if (isApiError(record.error) && record.error.status === 403) return <ForbiddenState />;
  if (isApiError(record.error) && record.error.status === 404) {
    return <NotFoundState listName="o registro de requisições" listHref={REQUEST_RECORDS_PATH} />;
  }
  if (!record.data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title={PAGE_TITLE} breadcrumb={<PageBreadcrumb trail={TRAIL} current={PAGE_TITLE} />} />
        <ErrorAlert message={errorMessage(record.error)} onRetry={() => void record.refetch()} />
      </div>
    );
  }

  const data = record.data;
  const title = requestTitle(data.method, data.route);
  const showChanges = canReadChanges && data.method.toUpperCase() !== "GET";

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-8">
      <DocumentTitle title={title} />
      <PageHeader
        title={title}
        className="pb-0"
        count={<RequestStatusBadge status={data.status} />}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={methodWord(data.method)} />}
      />
      <Section id="o-pedido" title="O pedido">
        <LabeledValueList>
          <LabeledValue label="Quando" value={<DateTime value={data.occurred_at} format="seconds" />} />
          <LabeledValue label="Quem fez" value={<ActorName actor={data} meId={meId} />} />
          <AssistantDetail connectionId={data.assistant_connection_id} listPath={REQUEST_RECORDS_PATH} />
          <LabeledValue label="Tipo" value={methodType(data.method)} />
          <LabeledValue label="Rota" value={<span className="break-all">{data.route}</span>} />
          <LabeledValue label="Parâmetros" value={<Params params={data.params} />} />
        </LabeledValueList>
      </Section>
      <Section id="o-resultado" title="O resultado">
        <LabeledValueList>
          <LabeledValue label="Resultado" value={statusText(data.status)} />
          <LabeledValue label="Duração" value={<Duration ms={data.duration_ms} />} />
        </LabeledValueList>
      </Section>
      <Section id="de-onde-veio" title="De onde veio">
        <LabeledValueList>
          <LabeledValue label="Endereço de IP" value={<Ip record={data} />} />
          <LabeledValue label="Dispositivo" value={<Device record={data} />} />
        </LabeledValueList>
      </Section>
      {showChanges ? (
        <Section id="relacionado" title="Relacionado">
          <TextLink
            href={changeRecordsHref({ requisicao: data.request_id })}
            className="self-start max-md:py-3"
          >
            Ver as alterações feitas por esta requisição
          </TextLink>
        </Section>
      ) : null}
    </div>
  );
}

export function RequestRecordPage({ id }: { id: string }) {
  const canRead = useCan("request_record:read");
  return canRead ? <RequestRecordDetail id={id} /> : <ForbiddenState />;
}
