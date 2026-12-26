"use client";

import { Archive, CircleCheck, FileText, Link2Off, SearchX, type LucideIcon } from "lucide-react";
import Link from "next/link";
import { useSearchParams } from "next/navigation";
import { useEffect, useRef, useState, type ReactNode } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DocumentTitle } from "@/components/shared/document-title";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { LoadingState } from "@/components/shared/loading-state";
import { Button } from "@/components/ui/button";
import { useCompanies } from "@/lib/account/queries";
import { isApiError } from "@/lib/api/api-error";
import { hasPermission } from "@/lib/permissions";
import { HOME_PATH } from "@/lib/routes";
import { UPLOAD_TEXTS } from "@/lib/upload-texts";

import { useImageTarget } from "../../api/image-target";
import type { TemplateImage } from "../../api/images";
import { uuidOrNull } from "../../lib/paths";
import { TEXTS } from "../../lib/texts";
import { LIBRARY_TEXTS, SendForm } from "../page/image-library-dialog";
import { useLeaveGuard } from "../use-leave-guard";
import { CLAUDE_TEXTS, copyText } from "./ask-claude";

export const SEND_IMAGE_TEXTS = {
  title: "Enviar imagem para o modelo",
  company: "Companhia",
  template: "Modelo",
  incomplete: "Link incompleto",
  missing: "Modelo não encontrado.",
  newLink: "Peça um novo link ao assistente.",
  toSystem: "Ir para o sistema",
  forbidden: "Você não pode enviar imagens para modelos desta companhia.",
  sent: "Imagem enviada. Volte à conversa e diga ao Claude onde colocar.",
  copyName: "Copiar nome",
  nameCopied: "Nome copiado.",
  another: "Enviar outra imagem",
  leaveBody: "O envio da imagem será cancelado.",
};

const FORM_TEXTS = {
  ...LIBRARY_TEXTS.image,
  submit: "Enviar imagem",
  limits: "PNG ou JPEG, até 5 MB",
  help: CLAUDE_TEXTS.reads,
};

function Frame({ children }: { children: ReactNode }) {
  return (
    <div className="mx-auto flex w-full max-w-md flex-col gap-6">
      <DocumentTitle title={SEND_IMAGE_TEXTS.title} />
      {children}
    </div>
  );
}

function GoToSystem({ variant }: { variant?: "ghost" }) {
  return (
    <Button asChild variant={variant} className={variant ? "self-end max-md:h-11" : undefined}>
      <Link href={HOME_PATH}>{SEND_IMAGE_TEXTS.toSystem}</Link>
    </Button>
  );
}

function Blocked({ icon, title, description }: { icon: LucideIcon; title: string; description?: string }) {
  return (
    <Frame>
      <EmptyState
        icon={icon}
        title={title}
        description={description}
        headingLevel={1}
        action={<GoToSystem />}
      />
    </Frame>
  );
}

function Sent({ image, onAnother }: { image: TemplateImage; onAnother: () => void }) {
  const message = useRef<HTMLParagraphElement>(null);
  useEffect(() => message.current?.focus(), []);
  return (
    <div className="flex flex-col gap-4">
      <p ref={message} tabIndex={-1} className="flex items-start gap-2 font-medium outline-none">
        <CircleCheck aria-hidden="true" className="mt-0.5 size-5 shrink-0 text-success" />
        {SEND_IMAGE_TEXTS.sent}
      </p>
      <p className="wrap-anywhere">{image.name}</p>
      <div className="flex flex-col gap-2 sm:flex-row">
        <Button type="button" variant="outline" className="max-md:h-11" onClick={() => void copyText(image.name, SEND_IMAGE_TEXTS.nameCopied)}>
          {SEND_IMAGE_TEXTS.copyName}
        </Button>
        <Button type="button" variant="outline" className="max-md:h-11" onClick={onAnother}>
          {SEND_IMAGE_TEXTS.another}
        </Button>
      </div>
    </div>
  );
}

function SendImage({ companyId, companyName, templateName }: { companyId: string; companyName: string; templateName: string }) {
  const heading = useRef<HTMLHeadingElement>(null);
  const [full, setFull] = useState<string | null>(null);
  const [sending, setSending] = useState(false);
  const [sent, setSent] = useState<TemplateImage | null>(null);
  const guard = useLeaveGuard(() => (sending ? "ask" : "leave"));

  useEffect(() => {
    if (!sending) return;
    const warn = (event: BeforeUnloadEvent) => event.preventDefault();
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, [sending]);

  return (
    <Frame>
      <GoToSystem variant="ghost" />
      <h1 ref={heading} tabIndex={-1} className="text-xl font-semibold tracking-tight outline-none sm:text-2xl">
        {SEND_IMAGE_TEXTS.title}
      </h1>
      <LabeledValueList>
        <LabeledValue label={SEND_IMAGE_TEXTS.company} value={<span className="wrap-anywhere">{companyName}</span>} />
        <LabeledValue label={SEND_IMAGE_TEXTS.template} value={<span className="wrap-anywhere">{templateName}</span>} />
      </LabeledValueList>
      {sent ? (
        <Sent
          image={sent}
          onAnother={() => {
            setSent(null);
            heading.current?.focus();
          }}
        />
      ) : (
        <SendForm
          purpose="image"
          companyId={companyId}
          texts={FORM_TEXTS}
          full={full}
          onFull={setFull}
          onSending={setSending}
          onSent={(image) => {
            setSending(false);
            setSent(image);
          }}
        />
      )}
      <ConfirmDialog
        open={guard.open}
        onOpenChange={(open) => !open && guard.cancel()}
        title={UPLOAD_TEXTS.leaveTitle}
        description={SEND_IMAGE_TEXTS.leaveBody}
        confirmLabel={UPLOAD_TEXTS.leave}
        cancelLabel={UPLOAD_TEXTS.back}
        variant="default"
        onConfirm={guard.leave}
      />
    </Frame>
  );
}

function SendImageContent({ companyId, templateId }: { companyId: string; templateId: string }) {
  const companies = useCompanies();
  const company = companies.data?.find(({ id }) => id.toLowerCase() === companyId);
  const allowed = hasPermission(company?.membership, "printable_form_template:manage");
  const template = useImageTarget(companyId, templateId, { enabled: allowed });

  if (!companies.data) {
    return <Frame>{companies.isError ? <ErrorState onRetry={() => void companies.refetch()} /> : <LoadingState rows={3} mobileRows={3} />}</Frame>;
  }
  const missing = <Blocked icon={SearchX} title={SEND_IMAGE_TEXTS.missing} description={SEND_IMAGE_TEXTS.newLink} />;
  const forbidden = (
    <Frame>
      <ForbiddenState description={SEND_IMAGE_TEXTS.forbidden} />
    </Frame>
  );
  if (!company) return missing;
  if (!allowed) return forbidden;
  if (!template.data) {
    const { error } = template;
    if (isApiError(error) && error.status === 404) return missing;
    if (isApiError(error) && error.status === 403) return forbidden;
    if (isApiError(error) && error.code === "template_newer_format") return <Blocked icon={FileText} title={error.message} />;
    return <Frame>{error ? <ErrorState onRetry={() => void template.refetch()} /> : <LoadingState rows={3} mobileRows={3} />}</Frame>;
  }
  if (template.data.kind !== "document") return missing;
  if (template.data.archived) return <Blocked icon={Archive} title={TEXTS.archivedForEdit} />;
  return <SendImage companyId={company.id} companyName={company.name} templateName={template.data.name} />;
}

export function SendImagePage({ id }: { id: string }) {
  const companyId = uuidOrNull(useSearchParams().get("empresa"));
  const templateId = uuidOrNull(id);
  if (!companyId || !templateId) return <Blocked icon={Link2Off} title={SEND_IMAGE_TEXTS.incomplete} description={SEND_IMAGE_TEXTS.newLink} />;
  return <SendImageContent key={`${companyId}:${templateId}`} companyId={companyId} templateId={templateId} />;
}
