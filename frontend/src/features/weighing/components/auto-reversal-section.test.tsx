import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { aMember } from "@/test/factories";
import { restrictedTo } from "@/test/render";
import { notify } from "@/lib/notify";

import type { AutoReversal } from "../api/auto-reversal";
import { ME_ID, SCALE_ID, aScale } from "../test/factories";
import { renderPage, serveMe, serveMembers, serveScales } from "../test/helpers";
import { ScaleEditPage } from "./scale-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 8_000 });

const OFF: AutoReversal = {
  enabled: false,
  since: null,
  enabled_by_user_id: null,
  enabled_by_name: null,
  daily_cap: 3,
  used_last_24h: 0,
};
const ON: AutoReversal = {
  enabled: true,
  since: "2026-12-03T13:55:00Z",
  enabled_by_user_id: ME_ID,
  enabled_by_name: "Usuário Exemplo",
  daily_cap: 3,
  used_last_24h: 1,
};

function scaleWith(auto: AutoReversal) {
  return { ...aScale(), auto_reversal: auto };
}

function serveSwitch(answer: (enabled: boolean) => Response | AutoReversal) {
  const bodies: unknown[] = [];
  server.use(
    rawHttp.put(`${API_URL}/scales/:id/auto-reversal`, async ({ request }) => {
      const body = (await request.json()) as { enabled: boolean };
      bodies.push(body);
      const result = answer(body.enabled);
      return result instanceof Response ? result : HttpResponse.json({ data: scaleWith(result) });
    }),
  );
  return bodies;
}

describe("AutoReversalSection", () => {
  beforeEach(() => {
    resetNavigation();
    vi.restoreAllMocks();
    serveMe();
    serveMembers([aMember({ user_id: ME_ID, name: "Usuário Exemplo", role: "owner", permissions: [] })]);
  });

  it("lets the owner turn it on after a confirmation and off at once", async () => {
    serveScales([scaleWith(OFF)]);
    const bodies = serveSwitch((enabled) => (enabled ? ON : OFF));
    const success = vi.spyOn(notify, "success");
    renderPage(<ScaleEditPage id={SCALE_ID} />);

    const toggle = await screen.findByRole("switch", {
      name: "Estornar automaticamente os tickets excluídos ou com peso alterado na balança",
    });
    expect(toggle).not.toBeChecked();
    expect(screen.getByText("Limite por dia (quando ligado)")).toBeInTheDocument();
    expect(screen.getByText("3 estornos automáticos")).toBeInTheDocument();
    expect(screen.queryByText("Usados nas últimas 24 h")).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 3, name: "Como funciona" })).toBeInTheDocument();

    await userEvent.click(toggle);
    const dialog = await screen.findByRole("alertdialog", { name: "Ligar o estorno automático nesta balança?" });
    expect(within(dialog).getByText(/tickets da balança Balança da matriz que forem excluídos/)).toBeInTheDocument();
    expect(bodies).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Ligar estorno automático" }));

    await waitFor(() => expect(toggle).toBeChecked());
    expect(bodies).toEqual([{ enabled: true }]);
    expect(success).toHaveBeenCalledWith("Estorno automático ligado nesta balança.");
    expect(screen.getByText(/^Ligado desde .*, por Usuário Exemplo\.$/)).toBeInTheDocument();
    expect(screen.getByText("1 de 3")).toBeInTheDocument();

    await userEvent.click(toggle);
    await waitFor(() => expect(toggle).not.toBeChecked());
    expect(bodies).toEqual([{ enabled: true }, { enabled: false }]);
    expect(success).toHaveBeenCalledWith("Estorno automático desligado. O que for detectado agora vai para revisão.");
  });

  it("keeps the switch off when the API refuses", async () => {
    serveScales([scaleWith(OFF)]);
    serveSwitch(() => HttpResponse.json({ error: { code: "forbidden", message: "Só um dono pode fazer isso." } }, { status: 403 }));
    const failure = vi.spyOn(notify, "error");
    renderPage(<ScaleEditPage id={SCALE_ID} />);

    const toggle = await screen.findByRole("switch");
    await userEvent.click(toggle);
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Ligar estorno automático" }));
    await waitFor(() => expect(failure).toHaveBeenCalledWith("Só um dono pode fazer isso."));
    expect(toggle).not.toBeChecked();
  });

  it("shows the cap reached and reads only for someone who is not the owner", async () => {
    serveScales([scaleWith({ ...ON, used_last_24h: 3 })]);
    renderPage(<ScaleEditPage id={SCALE_ID} />, { membership: restrictedTo("scale:read") });

    expect(await screen.findByText(/^Ligado desde /)).toBeInTheDocument();
    expect(screen.queryByRole("switch")).not.toBeInTheDocument();
    expect(screen.getByText("Só um dono da companhia liga ou desliga.")).toBeInTheDocument();
    expect(
      screen.getByText(
        "O limite das últimas 24 horas foi atingido. Os próximos tickets excluídos ou alterados vão para revisão.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("3 de 3")).toBeInTheDocument();
  });
});
