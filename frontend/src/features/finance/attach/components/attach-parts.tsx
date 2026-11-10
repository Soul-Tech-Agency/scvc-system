"use client";

import { Link2Off, Lock, SearchX, ShieldOff } from "lucide-react";
import Link from "next/link";
import { useEffect, useRef, type ReactNode } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { HOME_PATH } from "@/lib/routes";

import type { AttachTargetItem } from "../api/paths";
import { ATTACH_LIMIT, type AttachKind } from "../lib/link";
import { ATTACH_TEXTS, describeTarget, sharedLine, targetsHeading } from "../lib/texts";

export function GoToSystem({ variant = "default" }: { variant?: "default" | "ghost" | "outline" }) {
  return (
    <Button asChild variant={variant} className="max-md:h-11">
      <Link href={HOME_PATH}>{ATTACH_TEXTS.toSystem}</Link>
    </Button>
  );
}

type Blocking = "incomplete" | "stranger" | "missing" | "forbidden";

const BLOCKING = {
  incomplete: { icon: Link2Off, title: ATTACH_TEXTS.incompleteTitle },
  stranger: { icon: ShieldOff, title: ATTACH_TEXTS.strangerTitle },
  missing: { icon: SearchX, title: ATTACH_TEXTS.missingTitle },
  forbidden: { icon: Lock, title: "Sem permissão para anexar" },
} as const;

const BLOCKING_TEXT: Readonly<Record<Exclude<Blocking, "forbidden">, string>> = {
  incomplete: ATTACH_TEXTS.incompleteText,
  stranger: ATTACH_TEXTS.strangerText,
  missing: ATTACH_TEXTS.missingText,
};

export function BlockingState({ kind, text, attached = [] }: { kind: Blocking; text?: string; attached?: string[] }) {
  const { icon, title } = BLOCKING[kind];
  const body = text ?? (kind === "forbidden" ? "" : BLOCKING_TEXT[kind]);
  return (
    <EmptyState
      icon={icon}
      title={title}
      headingLevel={1}
      description={
        <>
          {body}
          {attached.length > 0 ? <span className="mt-2 block">{`Já anexados: ${attached.join(", ")}.`}</span> : null}
        </>
      }
      action={<GoToSystem />}
    />
  );
}

const FOCUS_RECHECK_MS = [100, 400, 1000, 2000, 3500];
const FOCUS_GUARD_MS = 4000;

export function FocusedHeading({ children, id }: { children: ReactNode; id?: string }) {
  const ref = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    const element = ref.current;
    if (!element) return;
    element.focus();
    // Hydration and the router can drop the focus right after mount, at any point under load.
    // For a few seconds, take it back whenever the heading loses it to nobody (body); a person
    // who moved to another element, or started interacting, keeps theirs.
    const deadline = Date.now() + FOCUS_GUARD_MS;
    const retake = () => {
      const active = document.activeElement;
      if (Date.now() < deadline && (!active || active === document.body)) element.focus();
    };
    const onBlur = () => window.setTimeout(retake, 0);
    element.addEventListener("blur", onBlur);
    const timers = FOCUS_RECHECK_MS.map((delay) => window.setTimeout(retake, delay));
    return () => {
      element.removeEventListener("blur", onBlur);
      timers.forEach((timer) => window.clearTimeout(timer));
    };
  }, []);
  return (
    <h1 ref={ref} id={id} tabIndex={-1} className="text-xl font-semibold tracking-tight outline-none sm:text-2xl">
      {children}
    </h1>
  );
}

function countBadge(item: AttachTargetItem) {
  if (item.documents_count === null) return null;
  const full = item.documents_count >= ATTACH_LIMIT;
  return (
    <Badge variant={full ? "warning" : "outline"}>{`${item.documents_count} de ${ATTACH_LIMIT}`}</Badge>
  );
}

function TargetItem({ kind, item }: { kind: AttachKind; item: AttachTargetItem }) {
  return (
    <li className="flex flex-col gap-1 rounded-md border p-3 sm:flex-row sm:items-center sm:justify-between sm:gap-3">
      <span className="min-w-0 wrap-anywhere">{describeTarget(kind, item)}</span>
      <span className="flex flex-wrap items-center gap-2">
        {item.state === "reversed" ? <Badge variant="secondary">{ATTACH_TEXTS.reversedBadge}</Badge> : null}
        {item.offset ? <Badge variant="secondary">{ATTACH_TEXTS.offsetBadge}</Badge> : null}
        {countBadge(item)}
      </span>
    </li>
  );
}

export function TargetsSection({ kind, targets }: { kind: AttachKind; targets: AttachTargetItem[] }) {
  const visible = targets.slice(0, 5);
  const rest = targets.slice(5);
  return (
    <section aria-labelledby="attach-where" className="flex flex-col gap-2">
      <h2 id="attach-where" className="text-base font-medium">
        {targetsHeading(kind, targets.length)}
      </h2>
      <ul className="flex flex-col gap-2">
        {visible.map((item) => (
          <TargetItem key={item.id} kind={kind} item={item} />
        ))}
      </ul>
      {rest.length > 0 ? (
        <Collapsible className="flex flex-col gap-2">
          <CollapsibleTrigger asChild>
            <Button type="button" variant="ghost" className="w-fit max-md:h-11">{`Ver as ${rest.length}`}</Button>
          </CollapsibleTrigger>
          <CollapsibleContent>
            <ul className="flex flex-col gap-2">
              {rest.map((item) => (
                <TargetItem key={item.id} kind={kind} item={item} />
              ))}
            </ul>
          </CollapsibleContent>
        </Collapsible>
      ) : null}
      {targets.length > 1 ? <p className="text-sm text-muted-foreground">{sharedLine(kind, targets.length)}</p> : null}
    </section>
  );
}
