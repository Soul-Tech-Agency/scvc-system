import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { PublicFlowProvider, type PublicFlow } from "@/lib/public-flow";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { ConfirmCodeForm } from "./confirm-code-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const WRONG = "Código incorreto ou vencido. Confira os números ou peça um novo código.";
const MANY_WRONG = "Depois de 5 erros o código deixa de valer. Peça um novo código.";

const login: PublicFlow = {
  contact: "+5514999991111",
  purpose: "login",
  alternate: null,
  codeRequestedAt: 0,
};

const code = () => screen.getByRole("textbox", { name: "Código de 6 dígitos" });

async function typeWrongCode() {
  await userEvent.type(code(), "000000");
  await waitFor(() => expect(code()).toHaveValue(""));
  await waitFor(() => expect(code()).toHaveFocus());
}

describe("ConfirmCodeForm after asking for a new code", () => {
  beforeEach(() => {
    resetNavigation();
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    server.use(
      http.post("/auth/sessions", ({ response }) => response(422).json(errorBody("invalid_code", WRONG))),
      http.post("/auth/codes", ({ response }) => response(202).json({ data: { status: "accepted" } })),
    );
  });

  it("counts the wrong tries again, because a new code starts with none", async () => {
    renderWithProviders(
      <PublicFlowProvider initialFlow={login}>
        <ConfirmCodeForm returnPath={null} />
      </PublicFlowProvider>,
    );
    for (let attempt = 1; attempt <= 3; attempt += 1) await typeWrongCode();
    expect(code()).toHaveAccessibleDescription(`${WRONG} ${MANY_WRONG}`);

    await userEvent.click(await screen.findByRole("button", { name: "Pedir novo código" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Pedir novo código" })).not.toBeInTheDocument());
    await typeWrongCode();

    expect(screen.queryByText(MANY_WRONG)).not.toBeInTheDocument();
  });
});
