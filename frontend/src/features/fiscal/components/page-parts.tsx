"use client";

import { CircleAlert, Info, Plus, SearchX, type LucideIcon } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { CLEAR_FILTERS_LABEL } from "@/components/shared/filter-bar";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCanAny } from "@/lib/account/active-company-context";
import type { Invoice } from "@/lib/records/invoices";
import { cn } from "@/lib/utils";

export const READ_ONLY_TEXT = "Você pode ver estes dados, mas não pode alterá-los.";
export const REFRESH_LABEL = "Atualizar";
export const RETRY_LABEL = "Tentar de novo";

export function FilteredEmpty({ description, onClear }: { description: ReactNode; onClear: () => void }) {
  return (
    <EmptyState
      icon={SearchX}
      title="Nada encontrado"
      description={description}
      action={
        <Button type="button" variant="outline" onClick={onClear}>
          {CLEAR_FILTERS_LABEL}
        </Button>
      }
    />
  );
}

export function CreateLink({
  href,
  children,
  icon: Icon = Plus,
}: {
  href: string;
  children: ReactNode;
  icon?: LucideIcon;
}) {
  return (
    <Button asChild>
      <Link href={href}>
        <Icon aria-hidden="true" data-icon="inline-start" />
        {children}
      </Link>
    </Button>
  );
}

export function ListCount({ text }: { text: string | null }) {
  return <span aria-live="polite">{text}</span>;
}

export function InfoNotice({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <Alert variant="info" role="status" className={className}>
      <Info aria-hidden="true" />
      <AlertDescription>{children}</AlertDescription>
    </Alert>
  );
}

export function ReadOnlyNotice() {
  return <InfoNotice>{READ_ONLY_TEXT}</InfoNotice>;
}

export function FilesDoNotChangeText({ invoice }: { invoice: Pick<Invoice, "kind"> }) {
  const mayImport = useCanAny(["invoice:create", "invoice_import:create"]);
  const canImport = mayImport && invoice.kind === "nfe";
  return (
    <>
      Os arquivos não mudam.{" "}
      {canImport ? (
        <>
          Para incluir ou confirmar o XML, use <TextLink href="/fiscal/importar">Importar notas</TextLink>.{" "}
        </>
      ) : null}
      Se é a nota errada, remova-a e anexe a certa.
    </>
  );
}

export function ErrorNotice({
  message,
  children,
  role = "alert",
  className,
}: {
  message: ReactNode;
  children?: ReactNode;
  role?: "alert" | "status";
  className?: string;
}) {
  return (
    <Alert variant="destructive" role={role} className={className}>
      <CircleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-2">
        {typeof message === "string" ? <p>{message}</p> : message}
        {children}
      </AlertDescription>
    </Alert>
  );
}

export function AlertButton({
  onClick,
  children,
  disabled,
}: {
  onClick: () => void;
  children: ReactNode;
  disabled?: boolean;
}) {
  return (
    <Button
      type="button"
      variant="outline"
      size="sm"
      disabled={disabled}
      onClick={onClick}
      className="text-foreground max-md:h-11"
    >
      {children}
    </Button>
  );
}

export function TitleSkeleton() {
  return <Skeleton data-testid="title-skeleton" className="mb-6 h-8 w-56 max-w-full" />;
}

export function BlocksSkeleton({ blocks = 4, className }: { blocks?: number; className?: string }) {
  return (
    <div role="status" aria-busy="true" className={cn("flex flex-col gap-4", className)}>
      <span className="sr-only">Carregando…</span>
      {Array.from({ length: blocks }, (_, index) => (
        <div key={index} className="flex flex-col gap-2">
          <Skeleton className="h-4 w-32" />
          <Skeleton className="h-10" />
        </div>
      ))}
    </div>
  );
}

export function SectionHeading({ id, children }: { id: string; children: ReactNode }) {
  return (
    <h2 id={id} tabIndex={-1} className="text-lg font-semibold tracking-tight outline-none">
      {children}
    </h2>
  );
}
