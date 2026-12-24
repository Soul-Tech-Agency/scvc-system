import { CircleHelp } from "lucide-react";
import type { ReactNode } from "react";

import type { LayoutCard } from "../api/types";
import { CARD } from "../lib/texts";
import { CardFrame } from "./card-frame";

export function UnsupportedBody() {
  return (
    <div className="flex items-start gap-2">
      <CircleHelp aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
      <p>{CARD.unsupported}</p>
    </div>
  );
}

export function UnsupportedCard({
  card,
  title,
  menu,
  className,
}: {
  card: LayoutCard;
  title: string;
  menu: ReactNode;
  className?: string;
}) {
  return (
    <CardFrame id={card.id} title={title} menu={menu} className={className}>
      <UnsupportedBody />
    </CardFrame>
  );
}
