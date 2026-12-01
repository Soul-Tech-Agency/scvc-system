import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import type { ReactElement } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { createQueryClient } from "@/lib/query-client";
import { anIntegrationKey, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { KEY_CATALOG } from "../test/integration-key-factories";
import { IntegrationKeyCreatePage, IntegrationKeyEditPage } from "./integration-key-form";
import { IntegrationKeysPage } from "./integration-keys-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const scale = anIntegrationKey();
const SESSION_ENDED = "Sua sessão terminou. Entre de novo para continuar.";
const COMPANY_REQUIRED = "Escolha a companhia para continuar.";

function serveCatalog() {
  server.use(http.get("/permissions", ({ response }) => response(200).json({ data: KEY_CATALOG, implied: {}, not_configured: [] })));
}

function renderWithShell(ui: ReactElement) {
  const onUnauthenticated = vi.fn();
  const onCompanyRequired = vi.fn();
  const queryClient = createQueryClient({ onUnauthenticated, onCompanyRequired });
  renderInCompany(ui, { queryClient });
  return { onUnauthenticated, onCompanyRequired };
}

async function fillAndSubmit() {
  await userEvent.type(
    screen.getByRole("textbox", { name: "Nome da chave" }),
    "Automação da balança",
  );
  await userEvent.click(await screen.findByRole("checkbox", { name: "Criar Tickets" }));
  await userEvent.click(screen.getByRole("button", { name: "Criar chave" }));
}

describe("Integration keys when the session or the company is lost", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("sends the person to sign in when creating a key answers 401", async () => {
    serveCatalog();
    server.use(
      http.post("/integration-keys", ({ response }) =>
        response(401).json(errorBody("unauthenticated", SESSION_ENDED)),
      ),
    );
    const { onUnauthenticated } = renderWithShell(<IntegrationKeyCreatePage />);

    await fillAndSubmit();

    await waitFor(() => expect(onUnauthenticated).toHaveBeenCalledTimes(1));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("opens the company picker when creating a key answers 400 company_required", async () => {
    serveCatalog();
    server.use(
      http.post("/integration-keys", ({ response }) =>
        response(400).json(errorBody("company_required", COMPANY_REQUIRED)),
      ),
    );
    const { onCompanyRequired } = renderWithShell(<IntegrationKeyCreatePage />);

    await fillAndSubmit();

    await waitFor(() => expect(onCompanyRequired).toHaveBeenCalledTimes(1));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("sends the person to sign in when saving a key answers 401", async () => {
    serveCatalog();
    server.use(
      http.get("/integration-keys/{id}", ({ response }) => response(200).json({ data: scale })),
      http.patch("/integration-keys/{id}", ({ response }) =>
        response(401).json(errorBody("unauthenticated", SESSION_ENDED)),
      ),
    );
    const { onUnauthenticated } = renderWithShell(<IntegrationKeyEditPage id={scale.id} />);

    await screen.findByRole("checkbox", { name: "Ver Tickets" });
    await userEvent.type(screen.getByRole("textbox", { name: "Nome da chave" }), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(onUnauthenticated).toHaveBeenCalledTimes(1));
  });

  it("sends the person to sign in when revoking a key answers 401", async () => {
    server.use(
      http.get("/integration-keys", ({ response }) => response(200).json(pageOf([scale]))),
      http.delete("/integration-keys/{id}", ({ response }) =>
        response(401).json(errorBody("unauthenticated", SESSION_ENDED)),
      ),
    );
    const { onUnauthenticated } = renderWithShell(
      <NuqsTestingAdapter>
        <IntegrationKeysPage />
      </NuqsTestingAdapter>,
    );

    await userEvent.click(
      await screen.findByRole("button", { name: "Ações de Automação da balança" }),
    );
    await userEvent.click(within(screen.getByRole("menu")).getByRole("menuitem", { name: "Revogar" }));
    await userEvent.click(
      within(screen.getByRole("alertdialog")).getByRole("button", { name: "Revogar" }),
    );

    await waitFor(() => expect(onUnauthenticated).toHaveBeenCalledTimes(1));
  });

  it("sends the person to sign in when the list answers 401", async () => {
    server.use(
      http.get("/integration-keys", ({ response }) =>
        response(401).json(errorBody("unauthenticated", SESSION_ENDED)),
      ),
    );
    const { onUnauthenticated } = renderWithShell(
      <NuqsTestingAdapter>
        <IntegrationKeysPage />
      </NuqsTestingAdapter>,
    );

    await waitFor(() => expect(onUnauthenticated).toHaveBeenCalledTimes(1));
  });
});
