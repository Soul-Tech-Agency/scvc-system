import type { Metadata } from "next";

import { MovementPage } from "@/features/inventory/components/movement-page";

export const metadata: Metadata = { title: "Movimento" };

export default async function MovementRoute({ params }: PageProps<"/estoque/movimentos/[id]">) {
  const { id } = await params;
  return <MovementPage id={id} />;
}
