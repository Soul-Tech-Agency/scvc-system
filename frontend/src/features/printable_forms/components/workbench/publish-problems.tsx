"use client";

import { CircleAlert } from "lucide-react";
import { useEffect, useRef } from "react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";

export const PROBLEMS_TEXTS = {
  title: "O modelo tem itens incompletos.",
  count: (n: number) => (n === 1 ? "1 problema" : `${n} problemas`),
  close: "Fechar",
  allFixed: "Todos os problemas foram corrigidos.",
};

export type Problem = { key: string; text: string; onSelect: () => void };

export function PublishProblems({ problems, onClose, focusKey }: { problems: readonly Problem[]; onClose: () => void; focusKey: number }) {
  const heading = useRef<HTMLHeadingElement>(null);

  useEffect(() => {
    if (focusKey > 0) heading.current?.focus();
  }, [focusKey]);

  return (
    <Alert variant="destructive" role="alert">
      <CircleAlert aria-hidden="true" />
      <AlertTitle>
        <h2 ref={heading} tabIndex={-1} className="outline-none focus-visible:ring-2 focus-visible:ring-ring">
          {PROBLEMS_TEXTS.title}
        </h2>
      </AlertTitle>
      <AlertDescription className="flex flex-col gap-2">
        <p>{PROBLEMS_TEXTS.count(problems.length)}</p>
        <ul className="flex flex-col gap-1">
          {problems.map((problem) => (
            <li key={problem.key}>
              <Button type="button" variant="link" className="h-auto whitespace-normal p-0 text-left text-destructive" onClick={problem.onSelect}>
                {problem.text}
              </Button>
            </li>
          ))}
        </ul>
        <Button type="button" variant="outline" size="sm" className="self-start max-md:h-11" onClick={onClose}>
          {PROBLEMS_TEXTS.close}
        </Button>
      </AlertDescription>
    </Alert>
  );
}
