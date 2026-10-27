import type { Metadata } from "next";

import { PlantingPage } from "@/features/farming/components/planting-page";

export const metadata: Metadata = { title: "Plantio" };

export default async function PlantingRoute({ params }: PageProps<"/lavoura/plantios/[id]">) {
  const { id } = await params;
  return <PlantingPage id={id} />;
}
