import { CircleHelp } from "lucide-react";
import type { ReactNode } from "react";

import type { LayoutCard } from "../api/types";
import type { Place } from "../lib/grid/geometry";
import { CARD } from "../lib/texts";
import { CardFrame } from "./card-frame";

export function UnsupportedBody() {
  return (
    <div data-card-item="" className="flex items-start gap-2">
      <CircleHelp aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
      <p data-card-clamp="" className="lg:line-clamp-(--state-lines)">
        {CARD.unsupported}
      </p>
    </div>
  );
}

export function UnsupportedCard({
  card,
  title,
  menu,
  place,
}: {
  card: LayoutCard;
  title: string;
  menu: ReactNode;
  place: Place;
}) {
  return (
    <CardFrame id={card.id} title={title} menu={menu} place={place}>
      <UnsupportedBody />
    </CardFrame>
  );
}
