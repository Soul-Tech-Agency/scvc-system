import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { AssistantConnection } from "@/lib/assistant-connections";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  aChangeRecord,
  aRequestRecord,
  aRequestRecordSummary,
  ana,
  lastQuery,
  me,
  renderPage,
  serveActors,
  serveAssistantConnections,
  serveChangeRecord,
  serveChangeRecords,
  serveMe,
  serveRequestRecord,
  serveRequestRecords,
} from "../test/helpers";
import { ChangeRecordPage } from "./change-record-page";
import { ChangeRecordsPage } from "./change-records-page";
import { RequestRecordPage } from "./request-record-page";
import { RequestRecordsPage } from "./request-records-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const CONNECTION_ID = "01960000-0000-7000-8000-0000000000e1";
const connection: AssistantConnection = {
  id: CONNECTION_ID,
  client_name: "Claude",
  user_id: ana.user_id,
  scope: "full",
  created_at: "2026-10-10T12:00:00Z",
  last_used_at: null,
  revoked_at: null,
};

describe("audit and the assistant", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
    serveActors();
  });

  it("marks a change made through an assistant", async () => {
    serveChangeRecords(() => [
      aChangeRecord({ id: "cr1", assistant_connection_id: CONNECTION_ID }),
      aChangeRecord({ id: "cr2", actor_id: me.id, actor_name: "Eu", assistant_connection_id: null }),
    ]);
    renderPage(<ChangeRecordsPage />);

    const table = await screen.findByRole("table", { name: "Registros de alterações" });
    expect(within(table).getAllByText("via assistente")).toHaveLength(1);
  });

  it("filters the change list by the chosen connection, named by member and assistant", async () => {
    const served = serveChangeRecords(() => [aChangeRecord()]);
    const connections = serveAssistantConnections([connection]);
    renderPage(<ChangeRecordsPage />);

    await screen.findByRole("table", { name: "Registros de alterações" });
    expect(lastQuery(served).has("assistant_connection_id")).toBe(false);
    await userEvent.click(screen.getByRole("combobox", { name: "Assistente: Todos" }));
    await userEvent.click(await screen.findByRole("option", { name: /Ana Souza · Claude/ }));

    await waitFor(() => expect(lastQuery(served).get("assistant_connection_id")).toBe(CONNECTION_ID));
    expect(lastQuery(connections).get("view")).toBe("company");
    expect(await screen.findByRole("combobox", { name: "Assistente: Ana Souza · Claude" })).toBeInTheDocument();
  });

  it("asks for the company's connections when the viewer is the owner", async () => {
    serveChangeRecords(() => [aChangeRecord()]);
    const connections = serveAssistantConnections([connection]);
    renderPage(<ChangeRecordsPage />, { searchParams: `?assistente=${CONNECTION_ID}` });

    expect(await screen.findByRole("combobox", { name: "Assistente: Ana Souza · Claude" })).toBeInTheDocument();
    expect(lastQuery(connections).get("view")).toBe("company");
  });

  it("reads Conexão encerrada for a connection that is not in the list", async () => {
    const served = serveRequestRecords(() => [aRequestRecordSummary()]);
    serveAssistantConnections([]);
    renderPage(<RequestRecordsPage />, { searchParams: `?assistente=${CONNECTION_ID}` });

    expect(await screen.findByRole("combobox", { name: "Assistente: Conexão encerrada" })).toBeInTheDocument();
    expect(lastQuery(served).get("assistant_connection_id")).toBe(CONNECTION_ID);
  });

  it("asks for the member's own connections when the viewer is not the owner", async () => {
    serveRequestRecords(() => [aRequestRecordSummary()]);
    const connections = serveAssistantConnections([connection]);
    renderPage(<RequestRecordsPage />, {
      membership: restrictedTo("request_record:read"),
      searchParams: `?assistente=${CONNECTION_ID}`,
    });

    await screen.findByRole("combobox", { name: /Assistente:/ });
    await waitFor(() => expect(connections.queries.length).toBeGreaterThan(0));
    expect(lastQuery(connections).get("view")).toBe("own");
  });

  it("shows the assistant row and the link to everything of the connection in a change", async () => {
    serveChangeRecord(aChangeRecord({ assistant_connection_id: CONNECTION_ID }));
    serveAssistantConnections([connection]);
    renderPage(<ChangeRecordPage id="cr1" />);

    const who = await screen.findByRole("region", { name: "Quem e quando" });
    expect(await within(who).findByText("via assistente · Claude de Ana Souza")).toBeInTheDocument();
    expect(within(who).getByRole("link", { name: "Ver tudo desta conexão" })).toHaveAttribute(
      "href",
      `/auditoria/alteracoes?assistente=${CONNECTION_ID}`,
    );
  });

  it("says the connection ended when a request's connection is not among the viewer's", async () => {
    serveRequestRecord(aRequestRecord({ assistant_connection_id: CONNECTION_ID }));
    serveAssistantConnections([]);
    renderPage(<RequestRecordPage id="rr1" />);

    expect(
      await screen.findByText("via assistente · conexão encerrada ou de outro membro"),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver tudo desta conexão" })).toHaveAttribute(
      "href",
      `/auditoria/requisicoes?assistente=${CONNECTION_ID}`,
    );
  });

  it("has no assistant row when the record was not made through an assistant", async () => {
    serveChangeRecord(aChangeRecord());
    renderPage(<ChangeRecordPage id="cr1" />);

    await screen.findByRole("region", { name: "Quem e quando" });
    expect(screen.queryByText("Assistente")).not.toBeInTheDocument();
  });
});
