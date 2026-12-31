# Deploy: the AI assistant (MCP server, #57 slice 1)

For the person who publishes. Nothing here is automated: each step is done by hand in EasyPanel (or the platform in use). Rules behind it: [ADR 0001](../adr/0001-mcp-server.md), `backend/app/CLAUDE.md` (the API's variables), `backend/mcp/CLAUDE.md` (the MCP server).

## What runs

| Service | Binary | Public address | Talks to |
|---|---|---|---|
| API (exists) | `app` (`cargo build --release -p app`) | `https://api.<domain>` | Postgres, S3 |
| MCP (new) | `mcp` (`cargo build --release -p mcp`), same workspace, same Rust toolchain | `https://mcp.<domain>` | only the API, on the internal network |

The MCP server has no database, no bucket, and no state: it can be stopped, restarted, or redeployed at any time, and stopping it ends every assistant's access at once. It needs no migration. The API's migrations for the assistant (in `auth`, `party`, and `audit`) are additive and run at the API's startup, as always.

## Order

1. Generate the shared secret once: `openssl rand -base64 48`. It goes into both services as `MCP_INTROSPECTION_SECRET`, and nowhere else (not in the repository, a chat, or a log).
2. Set the API's new variables (below) and redeploy the API. Check `GET https://api.<domain>/.well-known/oauth-authorization-server` answers JSON.
3. Create the `mcp` service with its variables (below), its domain `mcp.<domain>` with HTTPS, and deploy it. Check `GET https://mcp.<domain>/.well-known/oauth-protected-resource` answers JSON whose `resource` is exactly `MCP_PUBLIC_URL`.
4. Deploy the frontend with the assistant screens (consent at `/conectar-assistente`, the company's assistant setting, "Assistentes conectados").
5. In the system, an owner enables the assistant for the company (Configurações da companhia), then a member adds the connector in Claude (below).

To turn the assistant off for everyone: stop the `mcp` service. To turn it off in the API too: remove the four `ASSISTANT_*`/`MCP_*` variables below and redeploy; the OAuth routes then answer 404 and any assistant token 401. Per company, the owner disables it on the screen, which revokes the company's connections.

## The API's variables (new)

All four required variables together, or none (none: the assistant is off). With only some set, the API doesn't start, and says which one is missing.

| Variable | Value |
|---|---|
| `ASSISTANT_ISSUER_URL` | the API's public URL, e.g. `https://api.<domain>` (no trailing path) |
| `APP_URL` | the frontend's public URL, e.g. `https://app.<domain>`; the consent page lives there |
| `MCP_PUBLIC_URL` | the MCP server's URL exactly as Claude will be given it, e.g. `https://mcp.<domain>/mcp`; every token is bound to it. Write it in lowercase and with a path (`/mcp`): both the API and the MCP normalize it as a URL (lowercased host, a bare host gets a trailing `/`), so a value with capitals or no path still works, but Claude is then given a different spelling than the one you typed |
| `MCP_INTROSPECTION_SECRET` | the secret of step 1 (at least 32 characters) |
| `ASSISTANT_REDIRECT_URIS` | optional; leave empty. The default allows Claude (`https://claude.ai/api/mcp/auth_callback`) and Claude Code (`http://localhost/callback`, `http://127.0.0.1/callback`, any port) |
| `ASSISTANT_MULTI_COMPANY` | optional, `false` by default (`deploy/docker-compose.yml` passes it to the api, as `${ASSISTANT_MULTI_COMPANY:-false}`). `true` lets one connection cover several companies, each with its own scope; with `false` the consent API refuses more than one company (422 `invalid` on `companies`). Turn it on only after the MCP server of this version is deployed |

In production the three URLs must be `https://`.

## The MCP server's variables

| Variable | Value |
|---|---|
| `BIND_ADDRESS` | where it listens inside the container, e.g. `0.0.0.0:8081` |
| `MCP_PUBLIC_URL` | the same value as the API's, e.g. `https://mcp.<domain>/mcp`; it is also the only `Host` the server accepts |
| `API_INTERNAL_URL` | the API on the internal network, e.g. `http://api:8080` (the service name in EasyPanel); never the public address |
| `API_PUBLIC_URL` | the API's public URL, e.g. `https://api.<domain>` (the same as `ASSISTANT_ISSUER_URL`) |
| `MCP_INTROSPECTION_SECRET` | the same secret as the API's |
| `RUST_LOG` | optional, `info` by default |

The server logs only the tool, the connection id, the status, the duration, and the API's request id; never arguments, answers, or tokens.

## One instance

Run **one** instance of each service. The limits (60 calls per minute per member and per company) are counted in memory; the API's counter is the one that decides, so a second MCP instance would not let anyone past the limits, but the API itself must stay at one instance (see Rate limit in `backend/app/docs/middleware.md`).

The MCP server's own per-IP budget for failed logins uses the TCP peer address; behind Traefik every client shares Traefik's address. That only affects requests with a malformed `Authorization` header: a valid token is never blocked by it.

## Reverse proxy (Traefik)

- `mcp.<domain>` → the `mcp` service's port, HTTPS only. The MCP answers with plain JSON (stateless, no long-lived streams), so the default timeouts are enough; Claude waits at most about 30 seconds for an answer, and each API call has a 30-second timeout.
- The API's port and the MCP's port are never published directly; only Traefik reaches them.
- Block `POST /oauth/introspect` on the API's public host (`api.<domain>`), e.g. with a Traefik router for that path answering 404 or 403: only the MCP server calls it, through `API_INTERNAL_URL`. The API already limits introspections with a wrong secret (600 a minute per IP, 6,000 across all IPs), but blocking it at the proxy keeps strangers from spending that shared budget at all.
- Unchanged from before, and worth checking while you are there: the API's photo and video route (`POST /observations/{id}/attachments`) needs a client body timeout and a minimum body rate at the proxy, so a client sending a body very slowly can't hold an upload slot until the 10-minute request timeout (see Uploads at once in `backend/app/docs/middleware.md`).

## The bucket (unchanged, worth checking)

Add a lifecycle rule to the S3 bucket that aborts incomplete multipart uploads after 1 day. A photo or video upload that drops halfway leaves an incomplete multipart upload that the API can't always clean up, and it is billed until aborted.

## Adding the connector in Claude

What a member does, once the owner has enabled the assistant for the company:

1. In Claude (claude.ai or the Claude app): Configurações → Conectores → Adicionar conector personalizado.
2. Name: the system's name; URL: the value of `MCP_PUBLIC_URL` (e.g. `https://mcp.<domain>/mcp`). Save.
3. Click Conectar. Claude opens the system's login (the usual code by e-mail or WhatsApp), then the consent page: tick the companies and choose, **for each ticked company**, one of two scopes, then confirm:
   - **"Somente consultar"** (the default for every company): the assistant only reads.
   - **"Acesso completo"**: the assistant also registers, edits and removes records of that company (always after a preview the member confirms in Claude, and never more than the member can do on the screens). It is an explicit click per company: it is never preselected, not even when reconnecting a connection that had it.

   A connection may mix them (read in one company, full in another). Several companies in one connection need `ASSISTANT_MULTI_COMPANY=true` on the API (see below); with it off, the consent offers one company.
4. Back in Claude, the connector shows as connected. Ask, e.g., "Quais contas a pagar vencem esta semana?".

In Claude Code: `claude mcp add --transport http <name> https://mcp.<domain>/mcp`, then `/mcp` to connect.

The member sees and revokes their connections in "Assistentes conectados"; the owner sees and revokes every connection of the company there.

## Checks after the deploy

- `curl -i https://mcp.<domain>/mcp -X POST` answers 401 with `WWW-Authenticate: Bearer resource_metadata="..."`.
- A test connection reads something, then revoking it on "Assistentes conectados" makes the next question in Claude ask to reconnect.
- The audit shows the reads with "via assistente".

## Funcionários, ponto e folha (#111, AC-8c; decisão do usuário P-016)

- Em nenhum escopo, `full` incluído, o assistente lê ou grava funcionários, ponto, folha ou pagamentos a funcionários: toda operação `staff_*`, `payroll_*`, `finance_employee_payment_*` e `finance_repeating_salary_lines_*` é recusada com 403 e "Dados de funcionários, ponto e folha de pagamento ficam fora do assistente: ele não lê nem altera. Use as telas do sistema." Qualquer outra recusa de permissão ao assistente vem com 403 e "Você não tem permissão para esta operação. Peça acesso ao administrador da empresa." (usuário, 2026-12-12). O assistente não recebe o saldo corrido (`balance_after`) dos lançamentos, só o saldo inicial e final de cada conta no período listado (`period_balances`), e só quando o período cobre meses inteiros já encerrados (do dia 1 ao último dia do mês, com esse último dia antes de hoje, no horário de São Paulo); em outro período, recebe os lançamentos sem esses saldos. O mesmo vale para o relatório de gastos, o relatório por categoria e o custo da secagem: a folha só entra quando o período cobre meses inteiros já encerrados; em outro período, ela não aparece em nenhuma linha nem total, e a resposta diz isso. Na posição do sócio, a conta da folha não aparece, nem os totais que contam com ela; a lista de posições de uma empresa com conta da folha não traz totais.
- Ficam de fora dessa regra só os perfis de encargos (`payroll_charge_profile_list`) e os centros de custo (`payroll_cost_center_list`), que não identificam nenhum funcionário.
- Dados de funcionários que aparecem dentro de outros registros (parceiros do tipo funcionário, títulos, auditoria) também são retirados das respostas do assistente, em todo escopo.
- As contas da folha (títulos de pagamento a funcionário ou de categoria da folha) também ficam de fora, em todo escopo: o assistente não as lê, não as altera e não dá, corrige nem estorna baixa nelas.
