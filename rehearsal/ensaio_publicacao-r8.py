#!/usr/bin/env python3
"""Ensaio 8: o 7 mais o que entrou depois de 39j. SO NA NUVEM.

  python3 ensaio_publicacao-r8.py --antiga A --nova N --volta V --pasta PASTA_NOVA
  python3 ensaio_publicacao-r8.py --autoteste

As migrations sao lidas das versoes (ensaio 7). Ver LEIA-r8.md.
"""
import datetime as dt
import importlib.util
import json
import sys
import time
from pathlib import Path

sys.dont_write_bytecode = True
_spec = importlib.util.spec_from_file_location("r7", Path(__file__).resolve().parent / "ensaio_publicacao-r7.py")
r7 = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(r7)
Parada, T, MOTIVO = r7.Parada, r7.T, r7.MOTIVO

r7.NOVA = "572f6fb6d16e7250aca810dadfba9406b8a71d92"
r7.VOLTA = "46a4c00ad62828a8d5f0274ce0996b37e071feb5"
ENTRADA, COMPRADO = 30 * T, 27 * T  # 500 e 450 sacas
SEMANA = [480] * 5 + [240, 0]

ITENS = (
    "nova: desfazer entrada já comprada, sem aceite, é recusado como na antiga",
    "nova: com a prévia e o aceite desfaz, o saldo é o mostrado, e compra, conta e pagamento não mudam",
    "volta: o saldo negativo é lido, e desfazer outra entrada já comprada é recusado como hoje",
    "nova: horário previsto gravado aparece na folha do ponto",
    "volta: sem o horário, a folha e a batida seguem, e excluir funcionário com horário funciona",
    "ida de novo: o horário continua lá, e a batida da volta aparece",
    "volta: a compra acima do saldo é aceita",
    "ida de novo: com o saldo já negativo tudo abre, a nova segue recusando e uma entrada soma",
    "nova: a exclusão definitiva de um parceiro é tratada pela fila",
    "antes da volta: nenhum PartnerPurged na fila",
)
(SEM_ACEITE, ACEITE, V_ESTOQUE, HORARIO, V_HORARIO, I_HORARIO, V_ACIMA, I_ACIMA, FILA, ANTES_DA_VOLTA) = ITENS

O_QUE_FAZER = ("NÃO pare a versão nova. Espere a fila esvaziar; evento com failed_at: "
               "`app requeue-failed --id <id>`. Só troque quando a contagem for 0: a volta não tem quem o trate "
               "no estoque, e o texto sobre o parceiro ficaria gravado")
CONTA_FILA = ("SELECT id, attempts, coalesce(failed_at::text, '') FROM outbox.events "
              "WHERE event_type = 'PartnerPurged'")


class Estado(r7.Estado):
    def prepara(self):
        super().prepara()
        for nome in ITENS:
            self.planeja(self.item(nome))
        self.escreve()

    # ---------- na antiga: duas entradas de 500 sacas com 450 compradas ----------

    def cria_dados(self):
        mes = super().cria_dados()
        self.tenta([SEM_ACEITE, ACEITE, V_ESTOQUE], self.prepara_usadas)
        return mes

    def prepara_usadas(self):
        caixa = self.api("POST", "/accounts", {
            "name": "Caixa do desfazer", "kind": "cash", "opening_balance": 10_000_000,
            "opening_on": self.hoje.isoformat()}, empresa=self.f)["id"]
        self.api("POST", "/board-prices", {"product_id": self.produto(), "price_per_sack": 12_000}, empresa=self.f)
        self.usadas = [self.entrada_usada(n, caixa) for n in (1, 2)]

    def entrada_usada(self, n, caixa):
        produtor = self.pessoa_nova(f"Produtor Exemplo Usado {n}", "producer", self.f)
        ticket = self.api("POST", "/manual-tickets", {
            "direction": "inbound", "product_id": self.produto(), "gross_weight_kg": 45_000,
            "tare_weight_kg": 15_000, "tractor_plate": f"HIJ1K2{n}", "reason": "paper_ticket",
            "partners": {"producer": produtor},
            "second_weighing_at": (dt.datetime.now(dt.timezone.utc) - dt.timedelta(minutes=3)).isoformat()},
            empresa=self.f)["id"]
        self.espera(120, "a entrada no estoque", lambda: self.ticket_lancado(self.f, ticket))
        compra, _ = self.compra(produtor, quantity=COMPRADO)
        conta = self.api("GET", f"/purchases/{compra}", empresa=self.f)["title_id"]
        self.api("POST", "/settlements", {
            "title_id": conta, "version": self.api("GET", f"/titles/{conta}", empresa=self.f)["version"],
            "installment_number": 1, "account_id": caixa, "amount": 100_000, "settled_on": self.hoje.isoformat()},
            empresa=self.f)
        usada = {"produtor": produtor, "ticket": ticket, "compra": compra, "conta": conta}
        usada["dinheiro"] = self.dinheiro(usada)
        return usada

    def dinheiro(self, usada):
        """A compra como a tela le, a conta dela e os pagamentos, linha por linha."""
        linhas = [self.api("GET", f"/purchases/{usada['compra']}", empresa=self.f)]
        for tabela in ("finance.titles", "finance.settlements"):
            linhas += [json.loads(r) for r, in self.sql(
                f"SELECT to_jsonb(t)::text FROM {tabela} t "
                f"WHERE position('{usada['conta']}' in to_jsonb(t)::text) > 0 ORDER BY t.id")]
        return linhas

    def mudou_dinheiro(self, usada):
        antes, agora = usada["dinheiro"], self.dinheiro(usada)
        if len(antes) != len(agora):
            return [f"linhas de compra, conta e pagamento: {len(antes)} -> {len(agora)}"]
        campos = sorted({c for a, b in zip(antes, agora) for c in a if a[c] != b.get(c)})
        return [f"o dinheiro mudou em {', '.join(campos)}"] if campos else []

    def pede_desfazer(self, ticket, ate):
        self.pede_ok(self.f, "POST", f"/tickets/{ticket}/revert", {"reason": MOTIVO})
        recusado = ate == "recusado"
        return self.espera(120, f"o desfazer {ate}", lambda: (
            t if (t := self.ticket(ticket))["stock_status"] == ("posted" if recusado else "reverted")
            and (not recusado or t["stock_rejection"] == "insufficient_stock") else None))

    # ---------- na nova ----------

    def grava_na_nova(self):
        super().grava_na_nova()
        if SEM_ACEITE not in self.recusadas:
            self.tenta([SEM_ACEITE, ACEITE, V_ESTOQUE], self.grava_desfazer_usado)
        self.tenta([HORARIO, V_HORARIO, I_HORARIO], self.grava_horario)
        self.tenta([FILA], self.grava_exclusao)

    def grava_desfazer_usado(self):
        usada = self.usadas[0]
        produtor, ticket = usada["produtor"], usada["ticket"]
        saldo = self.saldo_do(produtor)
        movimento = self.pede_desfazer(ticket, "recusado")["stock_movement_id"]
        erros = [] if (saldo, self.saldo_do(produtor)) == (ENTRADA - COMPRADO,) * 2 else ["o saldo mudou"]
        self.confere(SEM_ACEITE, erros + self.mudou_dinheiro(usada), "posted com insufficient_stock; nada mudou")
        previa = self.api("GET", f"/movements/{movimento}/reversal-preview", empresa=self.f)
        mostrado = previa["balance_after"]
        erros = [] if (previa["used"], previa["can_accept"], mostrado) == (True, True, -COMPRADO) else [
            f"prévia: usado {previa['used']}, aceita {previa['can_accept']}, saldo {mostrado}, "
            f"impedimentos {previa['blockers']}"]
        self.pede_ok(self.f, "POST", f"/movements/{movimento}/reversal-acceptance",
                     {"preview_token": previa["preview_token"]}, aceita=(204,))
        self.pede_desfazer(ticket, "feito")
        if self.saldo_do(produtor) != mostrado:
            erros.append(f"saldo {self.saldo_do(produtor)}, mostrado {mostrado}")
        self.confere(ACEITE, erros + self.mudou_dinheiro(usada), f"saldo {mostrado} g, o mostrado; dinheiro igual")

    def funcionario(self, nome, despesa):
        """So o registrado tem horario previsto, e dele o codigo exige salario e categoria."""
        parceiro = self.pessoa_nova(nome, "employee", self.fazenda)
        quem = self.api("POST", "/employees", {
            "partner_id": parceiro, "kind": "registered", "job_title": "Auxiliar", "salary": 200_000,
            "salary_category_id": despesa, "previous_month_paid": False,
            "admitted_on": self.primeiro.isoformat()}, empresa=self.fazenda)["id"]
        self.espera_salarios(quem, "launched")
        return quem

    def espera_salarios(self, quem, situacao):
        """A conta do salario nasce e some pela fila: sem esperar, os totais mudariam no meio de outra prova."""
        self.espera(120, f"os salários em {situacao}", lambda: self.sql(
            f"SELECT DISTINCT status FROM staff.salary_launches WHERE employee_id = '{quem}'") == [[situacao]])

    def folha(self, funcionario):
        return self.api("GET", f"/employees/{funcionario}/time-sheets/{self.hoje:%Y-%m}", empresa=self.fazenda)

    def horarios(self, funcionario):
        return self.api("GET", f"/employees/{funcionario}/work-schedules", empresa=self.fazenda)

    def grava_horario(self):
        despesa = self.api("POST", "/categories", {"name": "Salários inventados", "kind": "expense"},
                           empresa=self.fazenda)["id"]
        self.fica, self.sai = (self.funcionario(f"Funcionário Exemplo {n}", despesa) for n in ("Fica", "Sai"))
        for quem in (self.fica, self.sai):
            self.pede_ok(self.fazenda, "PUT", f"/employees/{quem}/work-schedules/{self.primeiro.isoformat()}",
                         {"minutes": SEMANA})
        self.horario = self.horarios(self.fica)
        previstos = sum(d["expected_minutes"] is not None for d in self.folha(self.fica)["days"])
        self.confere(HORARIO, [] if previstos and self.horario else [f"dias com previsto: {previstos}"],
                     f"{previstos} dias com previsto")

    def grava_exclusao(self):
        parceiro = self.pessoa_nova("Parceiro Exemplo Excluído", "customer", self.f)
        self.pede_ok(self.f, "DELETE", f"/partners/{parceiro}")
        self.pede_ok(self.f, "POST", f"/partners/{parceiro}/purge")
        self.espera(120, "o PartnerPurged sair da fila", lambda: not self.sql(CONTA_FILA))
        tratados = self.conta_linhas("inventory.inbox WHERE subscriber = 'inventory.PartnerPurged'")
        self.confere(FILA, [] if tratados else ["o estoque não marcou o evento"],
                     f"evento tratado pelo estoque ({tratados}) e fora da fila")

    # ---------- antes de parar a nova ----------

    def troca(self, estado, passo, de, para):
        if passo == "volta":
            self.tenta([ANTES_DA_VOLTA], self.confere_fila)
        super().troca(estado, passo, de, para)

    def confere_fila(self):
        limite = time.time() + 180
        while (presos := self.sql(CONTA_FILA)) and time.time() < limite:
            time.sleep(5)
        self.confere(ANTES_DA_VOLTA, [] if not presos else [
            f"{len(presos)} PartnerPurged na fila (id, tentativas, failed_at): {presos[:5]}. {O_QUE_FAZER}"],
            "contagem 0 antes de parar a nova")

    # ---------- a volta ----------

    def confere_volta(self):
        super().confere_volta()
        for nome, prova in ((V_ESTOQUE, self.volta_estoque), (V_HORARIO, self.volta_horario),
                            (V_ACIMA, self.volta_acima)):
            if nome not in self.recusadas:
                self.tenta([nome], prova)

    def volta_estoque(self):
        usada, outra = self.usadas
        linhas = self.api("GET", f"/stock-balances?owner_id={usada['produtor']}", empresa=self.f)
        lido = [linha["quantity"] for linha in linhas]
        erros = [] if lido == [-COMPRADO] else [f"saldo lido {lido}"]
        saldo = self.saldo_do(outra["produtor"])
        self.pede_desfazer(outra["ticket"], "recusado")
        if self.saldo_do(outra["produtor"]) != saldo:
            erros.append("o saldo da outra mudou")
        self.confere(V_ESTOQUE, erros + self.mudou_dinheiro(outra),
                     f"lê {-COMPRADO} g; a outra segue posted com insufficient_stock")

    def volta_horario(self):
        antes = self.folha(self.fica)["days_with_punches"]
        self.pede_ok(self.fazenda, "POST", f"/employees/{self.fica}/time-punches", {
            "punched_at": f"{self.hoje:%Y-%m}-01T00:01:00-03:00", "reason": "Batida inventada na volta"})
        depois = self.folha(self.fica)["days_with_punches"]
        codigo = self.pede(self.fazenda, "DELETE", f"/employees/{self.sai}")[0]
        erros = [] if depois == antes + 1 else [f"dias com batida {antes} -> {depois}"]
        if codigo != 200:
            erros.append(f"excluir respondeu {codigo}")
        else:
            self.espera_salarios(self.sai, "withdrawn")
        self.confere(V_HORARIO, erros, f"batida aceita e na folha; excluir {codigo}")

    def compra_acima(self):
        return {**self.pedido_acima(), "producer_note": "without_note"}

    def volta_acima(self):
        if r7.ACIMA in self.recusadas:
            raise Parada("a compra acima do saldo da antiga não foi preparada")
        saldo = self.saldo_do(self.sem_grao)
        self.acima_volta = self.api("POST", "/purchases", self.compra_acima(), empresa=self.f)["id"]
        self.espera(120, "a compra no estoque", lambda: self.saldo_do(self.sem_grao) == saldo - T)
        self.confere(V_ACIMA, [], f"aceita; saldo {saldo} -> {saldo - T} g")

    # ---------- ida de novo ----------

    def prova_recusa(self):
        for nome, prova in ((I_HORARIO, self.ida_horario), (I_ACIMA, self.ida_acima)):
            if nome not in self.recusadas:
                self.tenta([nome], prova)
        super().prova_recusa()  # por ultimo: ela poe a antiga pura no lugar

    def ida_horario(self):
        horario, folha = self.horarios(self.fica), self.folha(self.fica)
        previstos = sum(d["expected_minutes"] is not None for d in folha["days"])
        erros = [] if horario == self.horario else [f"horários {self.horario} -> {horario}"]
        if not previstos or not folha["days_with_punches"]:
            erros.append(f"(dias com previsto, com batida): {previstos}, {folha['days_with_punches']}")
        self.confere(I_HORARIO, erros, "mesmo horário; previsto e a batida da volta na folha")

    def ida_acima(self):
        saldo = self.saldo_do(self.sem_grao)
        erros = [] if saldo == -2 * T else [f"saldo {saldo}, e não {-2 * T}"]
        for caminho in ("/purchases", f"/purchases/{self.acima}", f"/purchases/{self.acima_volta}",
                        f"/stock-balances?owner_id={self.sem_grao}", f"/grain-debts?owner_id={self.sem_grao}"):
            codigo = self.pede(self.f, "GET", caminho)[0]
            if codigo != 200:
                erros.append(f"{caminho.split('?')[0]}: {codigo}")
        erros += self.recusado("outra compra", "purchase_above_balance", lambda: self.pede(
            self.f, "POST", "/purchases", self.compra_acima()))
        self.movimento("entry", T, dono=self.sem_grao)
        if self.saldo_do(self.sem_grao) != saldo + T:
            erros.append("a entrada não somou")
        self.confere(I_ACIMA, erros, f"abre; 422 purchase_above_balance; entrada leva {saldo} a {saldo + T} g")


def mais_escritas():
    rotas = r7.rotas
    r7.ESCRITAS["antiga"] += rotas("post", "/accounts", "/settlements", "/board-prices", "/manual-tickets")
    r7.ESCRITAS["nova"] += (rotas("post", "/tickets/{id}/revert", "/movements/{id}/reversal-acceptance",
                                  "/partners/{id}/purge", "/categories")
                            + rotas("delete", "/partners/{id}")
                            + rotas("put", "/employees/{id}/work-schedules/{starts_on}"))
    r7.ESCRITAS["volta"] += rotas("post", "/tickets/{id}/revert", "/purchases", "/employees/{id}/time-punches")


def autoteste():
    r7.autoteste()
    assert len(set(ITENS)) == len(ITENS) == 10
    assert not set(ITENS) & set(r7.ESPERAS + r7.NOVOS)
    assert len(SEMANA) == 7 and ENTRADA - COMPRADO > 0
    mais_escritas()
    assert ("delete", "/partners/{id}") in r7.ESCRITAS["nova"]
    print("autoteste 8: certo")


if __name__ == "__main__":
    if "--autoteste" in sys.argv:
        autoteste()
        sys.exit(0)
    mais_escritas()
    r7.Estado = Estado
    sys.exit(r7.principal())
