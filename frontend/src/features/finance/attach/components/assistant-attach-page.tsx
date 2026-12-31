"use client";

import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert } from "lucide-react";
import { useSearchParams } from "next/navigation";
import { useCallback, useMemo, useState } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorState } from "@/components/shared/error-state";
import { LoadingState } from "@/components/shared/loading-state";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Skeleton } from "@/components/ui/skeleton";
import { useCompanies } from "@/lib/account/queries";
import { useActiveCompanyId } from "@/lib/active-company";
import { isApiError } from "@/lib/api/api-error";

import { attachKeys, useAttachTargets } from "../api/attach-targets";
import type { AttachTargetItem } from "../api/paths";
import { isDocumentType, parseAttachLink, type AttachLink } from "../lib/link";
import { ATTACH_TEXTS, forbiddenText, fullText, otherCompanyText, titleOfPage } from "../lib/texts";
import { AttachContractForm } from "./attach-contract-form";
import { AttachDocumentsForm, type AttachedSummary } from "./attach-documents-form";
import { BlockingState, FocusedHeading, GoToSystem, TargetsSection } from "./attach-parts";
import { AttachSuccess } from "./attach-success";

type Blocked = { kind: "forbidden" | "gone"; message: string; attached: string[] };

function CompanyLine({ name, loading }: { name: string | null; loading: boolean }) {
  return (
    <div className="flex flex-wrap items-center gap-2">
      {name ? <p className="text-sm font-medium">{`Empresa: ${name}`}</p> : null}
      {loading ? (
        <div role="status" aria-busy="true">
          <span className="sr-only">Carregando…</span>
          <Skeleton className="h-5 w-40" />
        </div>
      ) : null}
      <div className="ml-auto">
        <GoToSystem variant="ghost" />
      </div>
    </div>
  );
}

function Frame({
  company,
  loading = false,
  children,
}: {
  company: string | null;
  loading?: boolean;
  children: React.ReactNode;
}) {
  return (
    <div className="mx-auto flex w-full max-w-2xl flex-col gap-6">
      <DocumentTitle title={company ? `Anexar · ${company}` : "Anexar"} />
      <CompanyLine name={company} loading={loading} />
      {children}
    </div>
  );
}


export function AssistantAttachPage() {
  const params = useSearchParams();
  const link = useMemo(() => parseAttachLink(params), [params]);
  if (!link) {
    return (
      <Frame company={null}>
        <BlockingState kind="incomplete" />
      </Frame>
    );
  }
  return <AttachContent link={link} />;
}

function AttachContent({ link }: { link: AttachLink }) {
  const companies = useCompanies();
  const activeId = useActiveCompanyId();
  const queryClient = useQueryClient();
  const [blocked, setBlocked] = useState<Blocked | null>(null);
  const [done, setDone] = useState<AttachedSummary | null>(null);
  const [round, setRound] = useState(0);

  const list = companies.data;
  const member = list ? (list.find((company) => company.id === link.companyId) ?? null) : null;
  const strangerCompany = Boolean(list && !member);
  const targets = useAttachTargets(link, { enabled: Boolean(member) });

  const handleBlocked = useCallback((next: { kind: "forbidden" | "gone"; message: string }, attached: string[]) => {
    setBlocked({ ...next, attached });
  }, []);

  const handleDone = useCallback(
    (summary: AttachedSummary) => {
      setDone(summary);
      void queryClient.invalidateQueries({ queryKey: attachKeys.all });
    },
    [queryClient],
  );

  if (companies.isLoadingError) {
    return (
      <Frame company={null}>
        <ErrorState onRetry={() => void companies.refetch()} />
      </Frame>
    );
  }
  if (!list) {
    return (
      <Frame company={null} loading>
        <LoadingState rows={3} mobileRows={3} />
      </Frame>
    );
  }
  if (strangerCompany || !member) {
    return (
      <Frame company={null}>
        <BlockingState kind="stranger" />
      </Frame>
    );
  }

  const companyName = member.name;
  const active = list.find((company) => company.id === activeId) ?? null;
  const other = active && active.id !== member.id ? active : null;

  if (targets.isLoadingError) {
    const error = targets.error;
    if (isApiError(error) && error.status === 403) {
      return (
        <Frame company={companyName}>
          <BlockingState kind="forbidden" text={forbiddenText(link.kind)} />
        </Frame>
      );
    }
    if (isApiError(error) && (error.status === 404 || error.status === 422)) {
      return (
        <Frame company={companyName}>
          <BlockingState kind={error.status === 422 ? "incomplete" : "missing"} />
        </Frame>
      );
    }
    return (
      <Frame company={companyName}>
        <ErrorState onRetry={() => void targets.refetch()} title={ATTACH_TEXTS.loadError} />
      </Frame>
    );
  }
  if (!targets.data) {
    return (
      <Frame company={companyName}>
        <LoadingState rows={3} mobileRows={3} />
      </Frame>
    );
  }

  const data = targets.data;
  const items: AttachTargetItem[] = data.targets;

  if (blocked) {
    return (
      <Frame company={companyName}>
        <BlockingState kind={blocked.kind === "forbidden" ? "forbidden" : "missing"} text={blocked.message || undefined} attached={blocked.attached} />
      </Frame>
    );
  }
  if (items.some((item) => item.state === "not_found")) {
    return (
      <Frame company={companyName}>
        <BlockingState kind="missing" />
      </Frame>
    );
  }

  const title = titleOfPage(link.kind, link.type && data.types.includes(link.type) ? link.type : null);
  const reversed = items.filter((item) => item.state === "reversed");
  const full = items.filter((item) => item.state === "full");
  const offsetCount = items.filter((item) => item.offset).length;
  const types = data.types.filter(isDocumentType);

  if (done) {
    return (
      <Frame company={companyName}>
        <AttachSuccess
          kind={link.kind}
          targets={items}
          names={done.names}
          documents={done.documents}
          canView={!other}
          onAnother={() => {
            setDone(null);
            setRound((value) => value + 1);
          }}
        />
      </Frame>
    );
  }

  return (
    <Frame company={companyName}>
      <div className="flex flex-col gap-2">
        <FocusedHeading>{title}</FocusedHeading>
        <p className="text-muted-foreground">{ATTACH_TEXTS.intro}</p>
      </div>
      {other ? (
        <Alert variant="info" role="status">
          <AlertDescription>{otherCompanyText(companyName, other.name)}</AlertDescription>
        </Alert>
      ) : null}
      <TargetsSection kind={link.kind} targets={items} />
      {reversed.length > 0 ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription>
            <p>{reversed[0].message}</p>
            {items.length > 1 ? <p>{ATTACH_TEXTS.reversedAsk}</p> : null}
          </AlertDescription>
        </Alert>
      ) : full.length > 0 ? (
        <Alert variant="warning" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription>
            {fullText(items.length === 1)}
          </AlertDescription>
        </Alert>
      ) : link.kind === "contrato" ? (
        <AttachContractForm key={round} link={link} existing={items[0].documents_count ?? 0} onDone={(names) => handleDone({ documents: [], names })} />
      ) : (
        <AttachDocumentsForm
          key={round}
          link={link}
          targets={items}
          types={types}
          offset={{ any: offsetCount > 0, all: offsetCount === items.length }}
          onBlocked={handleBlocked}
          onDone={handleDone}
        />
      )}
    </Frame>
  );
}
