import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";

import { TooLargeValue } from "./too-large-value";

const EXPLANATION = "O valor passa do que a tela mostra com exatidão. Valor exato: 9007199254740993 centavos.";

describe("TooLargeValue on a phone", () => {
  it("names its popover Valor muito grande, with no serious axe violation while open", async () => {
    setViewportWidth(360);
    render(<TooLargeValue explanation={EXPLANATION} />);

    await userEvent.click(screen.getByRole("button", { name: "Valor muito grande" }));

    const popover = await screen.findByRole("dialog", { name: "Valor muito grande" });
    expect(popover).toHaveTextContent(EXPLANATION);
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });
});
