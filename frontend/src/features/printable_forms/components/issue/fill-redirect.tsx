"use client";

import { useRouter, useSearchParams } from "next/navigation";
import { useEffect } from "react";

import { ErrorState } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LoadingState } from "@/components/shared/loading-state";
import { NotFoundState } from "@/components/shared/not-found-state";
import { isApiError } from "@/lib/api/api-error";

import { useTemplate } from "../../api/templates";
import { TEMPLATES_PATH, issueDocumentHref } from "../../lib/paths";
import { TEXTS } from "../../lib/texts";

export function FillRedirect({ id }: { id: string }) {
  const router = useRouter();
  const search = useSearchParams();
  const template = useTemplate(id);
  const kind = template.data?.kind;

  useEffect(() => {
    if (kind === "document") router.replace(issueDocumentHref(id, search.get("contrato") ?? undefined));
  }, [kind, id, router, search]);

  if (isApiError(template.error) && template.error.status === 403) return <ForbiddenState />;
  if (template.error && !(isApiError(template.error) && template.error.status === 404)) return <ErrorState onRetry={() => void template.refetch()} />;
  if (template.error || kind === "form") return <NotFoundState listName={TEXTS.templates} listHref={TEMPLATES_PATH} />;
  return <LoadingState rows={3} mobileRows={3} />;
}
