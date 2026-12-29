"use client";

import { Archive, Check, ChevronsUpDown, Plus } from "lucide-react";
import { useRouter } from "next/navigation";
import { useState } from "react";

import { COMPANY_KIND_LABEL, CompanyKindBadge } from "@/components/shared/company-badges";
import { Button } from "@/components/ui/button";
import {
  Command,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
} from "@/components/ui/command";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Separator } from "@/components/ui/separator";
import type { Company } from "@/lib/account/queries";
import { formatDocument } from "@/lib/formatters";
import { leavePage } from "@/lib/leaving";
import { CREATE_COMPANY_PATH, REMOVED_COMPANIES_PATH } from "@/lib/routes";

export const COMPANIES_LABEL = "Companhias";

export const SEARCH_COMPANY_LABEL = "Buscar companhia";
export const CREATE_COMPANY_LABEL = "Criar companhia";
export const REMOVED_COMPANIES_LABEL = "Companhias removidas";
const SEARCH_THRESHOLD = 5;

function matches(_value: string, search: string, keywords: string[] = []): number {
  const text = keywords.join(" ").toLocaleLowerCase("pt-BR");
  return text.includes(search.trim().toLocaleLowerCase("pt-BR")) ? 1 : 0;
}

function CompanyOption({ company }: { company: Company }) {
  return (
    <span className="flex min-w-0 flex-col">
      <span className="truncate font-medium">{company.name}</span>{" "}
      <span className="text-muted-foreground">
        {COMPANY_KIND_LABEL[company.kind]} ·{" "}
        <span className="tabular-nums">{formatDocument(company.document)}</span>
      </span>
    </span>
  );
}

export function CompanySwitcher({
  companies,
  active,
  onChoose,
  showRemoved = false,
}: {
  companies: readonly Company[];
  active: Company;
  onChoose: (company: Company) => void;
  showRemoved?: boolean;
}) {
  const router = useRouter();
  const [open, setOpen] = useState(false);
  const [announcement, setAnnouncement] = useState("");

  const choose = (company: Company) => {
    if (!open) return;
    setOpen(false);
    if (company.id === active.id) return;
    leavePage(() => {
      setAnnouncement(`Companhia ativa: ${company.name}`);
      onChoose(company);
    });
  };

  const leaveTo = (path: string) => {
    if (!open) return;
    setOpen(false);
    leavePage(() => router.push(path));
  };

  return (
    <>
      <Popover open={open} onOpenChange={setOpen}>
        <PopoverTrigger asChild>
          <Button
            type="button"
            variant="outline"
            title={active.name}
            className="min-w-0 max-w-full shrink justify-between gap-2 @max-[32rem]/header:gap-1 @max-[32rem]/header:px-1.5 @max-[32rem]/header:whitespace-normal"
          >
            <span className="max-w-60 @max-[32rem]/header:line-clamp-2 @max-[32rem]/header:text-left @max-[32rem]/header:text-xs @max-[32rem]/header:wrap-break-word @min-[32rem]/header:truncate">
              {active.name}
            </span>{" "}
            <CompanyKindBadge kind={active.kind} className="max-md:hidden @max-[32rem]/header:hidden" />
            <ChevronsUpDown aria-hidden="true" className="text-muted-foreground @max-[32rem]/header:size-3.5" />
          </Button>
        </PopoverTrigger>
        <PopoverContent
          aria-label={COMPANIES_LABEL}
          align="start"
          className="w-80 max-w-[calc(100vw-2rem)] p-1"
        >
          {companies.length > SEARCH_THRESHOLD ? (
            <Command label={SEARCH_COMPANY_LABEL} filter={matches} className="rounded-none bg-transparent p-0">
              <CommandInput placeholder={SEARCH_COMPANY_LABEL} />
              <CommandList>
                <CommandGroup>
                  {companies.map((company) => (
                    <CommandItem
                      key={company.id}
                      value={company.id}
                      keywords={[company.name, company.document, formatDocument(company.document)]}
                      data-checked={company.id === active.id}
                      onSelect={() => choose(company)}
                      className="items-start"
                    >
                      <CompanyOption company={company} />
                    </CommandItem>
                  ))}
                </CommandGroup>
              </CommandList>
            </Command>
          ) : (
            <ul className="flex flex-col gap-0.5">
              {companies.map((company) => {
                const isActive = company.id === active.id;
                return (
                  <li key={company.id}>
                    <button
                      type="button"
                      aria-current={isActive ? "true" : undefined}
                      onClick={() => choose(company)}
                      className="flex w-full items-start gap-2 rounded-sm px-2 py-1.5 text-left text-sm hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none max-md:min-h-11"
                    >
                      <CompanyOption company={company} />
                      {isActive ? (
                        <Check aria-hidden="true" className="mt-0.5 ml-auto size-4 shrink-0" />
                      ) : null}
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
          <Separator className="my-1" />
          <Button
            type="button"
            variant="ghost"
            className="w-full justify-start px-2 font-normal max-md:min-h-11"
            onClick={() => leaveTo(CREATE_COMPANY_PATH)}
          >
            <Plus aria-hidden="true" />
            {CREATE_COMPANY_LABEL}
          </Button>
          {showRemoved ? (
            <Button
              type="button"
              variant="ghost"
              className="w-full justify-start px-2 font-normal max-md:min-h-11"
              onClick={() => leaveTo(REMOVED_COMPANIES_PATH)}
            >
              <Archive aria-hidden="true" />
              {REMOVED_COMPANIES_LABEL}
            </Button>
          ) : null}
        </PopoverContent>
      </Popover>
      <p aria-live="polite" className="sr-only">
        {announcement}
      </p>
    </>
  );
}
