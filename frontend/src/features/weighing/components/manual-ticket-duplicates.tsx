import { TriangleAlert } from "lucide-react";
import Link from "next/link";

import { LINK_CLASS } from "@/components/shared/text-link";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { cn } from "@/lib/utils";

import type { DuplicateCheck } from "../api/manual-contract";
import { ticketHref } from "../lib/labels";

export const DUPLICATE_TITLE = "Atenção: pode ser o mesmo caminhão";
export const DUPLICATE_STATUS = "Atenção: pode ser um ticket repetido.";
const TAIL = "Confira se não é o mesmo caminhão. Você ainda pode registrar.";

export function duplicateText(plate: string, answer: DuplicateCheck): string {
  const codes = answer.matches?.map((match) => match.code) ?? [];
  if (answer.count === 1) {
    return codes.length > 0
      ? `Já existe o ticket ${codes[0]} com a placa ${plate} neste dia. ${TAIL}`
      : `Já existe um ticket com a placa ${plate} neste dia. ${TAIL}`;
  }
  return codes.length > 0
    ? `Já existem ${answer.count} tickets com a placa ${plate} neste dia: ${codes.join(", ")}. ${TAIL}`
    : `Já existem ${answer.count} tickets com a placa ${plate} neste dia. ${TAIL}`;
}

export function DuplicateWarning({ plate, answer }: { plate: string; answer: DuplicateCheck }) {
  const matches = answer.matches ?? [];
  return (
    <div className="mb-6">
      <Alert variant="warning">
        <TriangleAlert aria-hidden="true" />
        <AlertTitle>{DUPLICATE_TITLE}</AlertTitle>
        <AlertDescription className="flex flex-col items-start gap-2">
          <p>{duplicateText(plate, answer)}</p>
          {matches.length > 0 ? (
            <ul className="flex flex-wrap gap-x-4 gap-y-2">
              {matches.map((match) => (
                <li key={match.id}>
                  <Link
                    href={ticketHref(match.id)}
                    target="_blank"
                    rel="noopener"
                    className={cn(LINK_CLASS, "inline-flex min-h-8 items-center")}
                  >
                    {`Ver o ticket ${match.code}`}
                    <span className="sr-only"> (abre em outra aba)</span>
                  </Link>
                </li>
              ))}
            </ul>
          ) : null}
        </AlertDescription>
      </Alert>
      <p role="status" aria-live="polite" className="sr-only">
        {DUPLICATE_STATUS}
      </p>
    </div>
  );
}
