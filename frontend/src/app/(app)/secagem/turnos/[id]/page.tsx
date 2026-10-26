import type { Metadata } from "next";

import { ShiftPage } from "@/features/drying/components/shift-page";

export const metadata: Metadata = { title: "Turno de secagem" };

export default async function ShiftRoute({ params }: PageProps<"/secagem/turnos/[id]">) {
  const { id } = await params;
  return <ShiftPage id={id} />;
}
