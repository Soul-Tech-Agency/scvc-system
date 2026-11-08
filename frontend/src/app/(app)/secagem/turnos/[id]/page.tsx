import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { ShiftPage } from "@/features/drying/components/shift-page";

export const metadata: Metadata = { title: "Turno de secagem" };

export default async function ShiftRoute({ params }: PageProps<"/secagem/turnos/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <ShiftPage id={id} />
    </FreshPage>
  );
}
