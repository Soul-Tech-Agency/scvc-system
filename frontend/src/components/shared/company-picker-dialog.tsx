"use client";

import { Building2 } from "lucide-react";

import { CompanyList, CompanyListSkeleton } from "@/components/shared/company-list";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import type { Company } from "@/lib/account/queries";
import { errorMessage } from "@/lib/api/api-error";

export const PICKER_TITLE = "Escolha a companhia";
export const NO_COMPANY_TITLE = "Você ainda não tem uma companhia";
export const NO_COMPANY_DESCRIPTION =
  "Crie a sua ou peça a um dono para adicionar o seu e-mail ou celular a uma que já existe.";
export const COMPANIES_ERROR = "Não foi possível carregar suas companhias.";

export function CompanyPickerDialog({
  open,
  onOpenChange,
  companies,
  isPending,
  error,
  onRetry,
  onChoose,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  companies: readonly Company[] | undefined;
  isPending: boolean;
  error: unknown;
  onRetry: () => void;
  onChoose: (company: Company) => void;
}) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[calc(100svh-2rem)] overflow-y-auto">
        <DialogHeader>
          <DialogTitle>{PICKER_TITLE}</DialogTitle>
          <DialogDescription>Selecione a companhia para continuar.</DialogDescription>
        </DialogHeader>
        {companies ? (
          companies.length > 0 ? (
            <CompanyList
              companies={companies}
              onChoose={(company) => {
                if (open) onChoose(company);
              }}
            />
          ) : (
            <EmptyState
              icon={Building2}
              title={NO_COMPANY_TITLE}
              description={NO_COMPANY_DESCRIPTION}
              headingLevel={3}
            />
          )
        ) : error && !isPending ? (
          <ErrorAlert message={`${COMPANIES_ERROR} ${errorMessage(error)}`} onRetry={onRetry} />
        ) : (
          <CompanyListSkeleton />
        )}
      </DialogContent>
    </Dialog>
  );
}
