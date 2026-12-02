import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Activity, useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { anIntegrationKey } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { KEY_CATALOG, SCALE_KEY_SECRET } from "../test/integration-key-factories";
import { IntegrationKeyCreatePage } from "./integration-key-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const SECRET_PART = "q8ZkR2w1x9VbN3mP0aYtLcE7uJ5sHdG4iKoQrTfWzA1b";

function KeptRoute() {
  const [visible, setVisible] = useState(true);
  return (
    <>
      <button type="button" onClick={() => setVisible((shown) => !shown)}>
        {visible ? "Voltar" : "Avançar"}
      </button>
      <Activity mode={visible ? "visible" : "hidden"}>
        <IntegrationKeyCreatePage />
      </Activity>
    </>
  );
}

function serveCreate() {
  server.use(
    http.get("/permissions", ({ response }) => response(200).json({ data: KEY_CATALOG, implied: {}, not_configured: [] })),
    http.post("/integration-keys", ({ response }) =>
      response(201).json({ data: anIntegrationKey(), key: SCALE_KEY_SECRET }),
    ),
  );
}

async function createKey() {
  await userEvent.type(screen.getByRole("textbox", { name: "Nome da chave" }), "Automação da balança");
  await userEvent.click(await screen.findByRole("checkbox", { name: "Criar Tickets" }));
  await userEvent.click(screen.getByRole("button", { name: "Criar chave" }));
  return screen.findByRole("dialog", { name: "Chave criada" });
}

function keyBlocks(): HTMLTextAreaElement[] {
  return [...document.querySelectorAll("textarea")];
}

describe("The new key when the page is kept hidden by the router", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("never puts the key in the page's markup, only in the block's value", async () => {
    serveCreate();
    renderInCompany(<IntegrationKeyCreatePage />);

    const dialog = await createKey();

    expect(within(dialog).getByRole("textbox", { name: "Chave de integração" })).toHaveValue(
      SCALE_KEY_SECRET,
    );
    expect(document.documentElement.outerHTML).not.toContain(SECRET_PART);
  });

  it("wipes the key at once when the page is hidden, and starts over when it shows again", async () => {
    serveCreate();
    renderInCompany(<KeptRoute />);

    await createKey();
    act(() => {
      fireEvent.click(screen.getByRole("button", { name: "Voltar", hidden: true }));
    });

    expect(keyBlocks().every((block) => block.value === "")).toBe(true);
    expect(document.documentElement.outerHTML).not.toContain(SECRET_PART);
    await waitFor(() => expect(keyBlocks()).toHaveLength(0));
    expect(screen.queryByDisplayValue(SCALE_KEY_SECRET)).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Avançar" }));

    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(keyBlocks()).toHaveLength(0);
    expect(screen.getByRole("textbox", { name: "Nome da chave" })).toHaveValue("");
    expect(screen.getByRole("textbox", { name: "Nome da chave" })).toBeEnabled();
    expect(await screen.findByRole("checkbox", { name: "Criar Tickets" })).not.toBeChecked();
    const leaving = new Event("beforeunload", { cancelable: true });
    window.dispatchEvent(leaving);
    expect(leaving.defaultPrevented).toBe(false);
  });

  it("keeps a draft that never became a key when the page is hidden", async () => {
    serveCreate();
    renderInCompany(<KeptRoute />);

    await userEvent.type(screen.getByRole("textbox", { name: "Nome da chave" }), "Leitor");
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    await userEvent.click(screen.getByRole("button", { name: "Avançar" }));

    expect(screen.getByRole("textbox", { name: "Nome da chave" })).toHaveValue("Leitor");
  });
});
