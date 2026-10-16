import type { Metadata } from "next";

import { ScaleCreatePage } from "@/features/weighing/components/scale-form";

export const metadata: Metadata = { title: "Nova balança" };

export default function ScaleCreateRoute() {
  return <ScaleCreatePage />;
}
