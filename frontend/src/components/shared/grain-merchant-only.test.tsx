import { screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { aCompany } from "@/test/factories";
import { renderInCompany } from "@/test/render";

import { GrainMerchantOnly } from "./grain-merchant-only";

describe("GrainMerchantOnly", () => {
  it("shows its content to a grain merchant", () => {
    renderInCompany(
      <GrainMerchantOnly>
        <p>Conteúdo da cerealista</p>
      </GrainMerchantOnly>,
      { company: aCompany({ kind: "grain_merchant" }) },
    );

    expect(screen.getByText("Conteúdo da cerealista")).toBeInTheDocument();
  });

  it("shows the not available state to a farm, without rendering the content", () => {
    renderInCompany(
      <GrainMerchantOnly>
        <p>Conteúdo da cerealista</p>
      </GrainMerchantOnly>,
      { company: aCompany({ kind: "farm" }) },
    );

    expect(screen.getByText("Esta área não existe para a sua companhia")).toBeInTheDocument();
    expect(screen.queryByText("Conteúdo da cerealista")).not.toBeInTheDocument();
  });
});
