"use client";

import { useQuery } from "@tanstack/react-query";
import { FileSearch, Printer } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useId, useState } from "react";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { EmptyState } from "@/components/shared/empty-state";
import { SearchInput } from "@/components/shared/search-input";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { normalizeSearch } from "@/lib/normalize-search";
import { documentIssuePath, usableDocumentTemplatesQueryOptions, type DocumentTemplateSummary } from "@/lib/records/document-templates";

export const PRINT_CONTRACT_TEXTS = {
  button: "Imprimir contrato",
  title: "Qual modelo?",
  description: (name: string) => `Escolha o documento para o contrato ${name}.`,
  version: (n: number) => `Versão ${n}`,
  rowName: (name: string, n: number) => `${name}, versão ${n}`,
  search: "Buscar modelo",
  searchPlaceholder: "Buscar por nome",
  empty: "Nenhum modelo disponível para este contrato.",
  close: "Fechar",
};

const SEARCH_FROM = 9;

export function PrintContractButton({
  contractId,
  contractKind,
  contractName,
  describedBy,
}: {
  contractId: string;
  contractKind: "purchase" | "sale";
  contractName: string;
  describedBy?: string;
}) {
  const id = useId();
  const router = useRouter();
  const canRead = useCan("contract:read");
  const canIssue = useCan("printable_form:issue");
  const allowed = canRead && canIssue;
  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState("");
  const templates = useQuery({
    ...usableDocumentTemplatesQueryOptions(contractKind === "purchase" ? "purchase_contract" : "sale_contract"),
    enabled: allowed,
  });

  if (!allowed) return null;
  if (templates.isPending) return <Skeleton aria-hidden="true" className="h-9 w-40 max-sm:h-11" />;
  const list: DocumentTemplateSummary[] = templates.data ?? [];
  if (list.length === 0 && !open) return null;

  const choose = () => {
    if (list.length === 1) {
      router.push(documentIssuePath(list[0].id, contractId));
      return;
    }
    setSearch("");
    setOpen(true);
  };

  const term = normalizeSearch(search);
  const shown = term ? list.filter((template) => normalizeSearch(template.name).includes(term)) : list;

  return (
    <>
      <Button type="button" variant="outline" className="max-sm:h-11" aria-describedby={describedBy} onClick={choose}>
        <Printer aria-hidden="true" data-icon="inline-start" />
        {PRINT_CONTRACT_TEXTS.button}
      </Button>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent className="sm:max-w-md" aria-describedby={`${id}-description`}>
          <DialogHeader>
            <DialogTitle>{PRINT_CONTRACT_TEXTS.title}</DialogTitle>
            <DialogDescription id={`${id}-description`}>{PRINT_CONTRACT_TEXTS.description(contractName)}</DialogDescription>
          </DialogHeader>
          {list.length === 0 ? (
            <EmptyState icon={FileSearch} headingLevel={3} title={PRINT_CONTRACT_TEXTS.empty} description="" />
          ) : (
            <div className="flex flex-col gap-2">
              {list.length >= SEARCH_FROM ? (
                <SearchInput value={search} onSearch={setSearch} label={PRINT_CONTRACT_TEXTS.search} placeholder={PRINT_CONTRACT_TEXTS.searchPlaceholder} />
              ) : null}
              <ul className="flex max-h-96 flex-col divide-y overflow-auto rounded-md border">
                {shown.map((template) => (
                  <li key={template.id}>
                    <Link
                      href={documentIssuePath(template.id, contractId)}
                      aria-label={PRINT_CONTRACT_TEXTS.rowName(template.name, template.published_version ?? 1)}
                      className="flex min-h-12 items-center justify-between gap-3 px-3 hover:bg-accent focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring max-sm:min-h-14"
                    >
                      <span className="wrap-anywhere">{template.name}</span>
                      <span className="shrink-0 text-sm text-muted-foreground">{PRINT_CONTRACT_TEXTS.version(template.published_version ?? 1)}</span>
                    </Link>
                  </li>
                ))}
              </ul>
            </div>
          )}
          <DialogFooter>
            <Button type="button" variant="outline" className="max-sm:h-11 max-sm:w-full" onClick={() => setOpen(false)}>
              {list.length === 0 ? PRINT_CONTRACT_TEXTS.close : CANCEL_LABEL}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
