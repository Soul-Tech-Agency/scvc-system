#!/usr/bin/env python3
"""Ensaio da publicacao 4: r3 -> r4, volta e ida de novo. SO NA NUVEM.

Na raiz do repositorio, com ensaio_publicacao.py, -r1.py, -r2b.py e -r3.py na mesma pasta deste arquivo:
  python3 ensaio_publicacao-r4.py --pasta PASTA_NOVA
Reusa os ensaios anteriores e troca so o que muda. Ver LEIA-r4.md.
"""
import datetime as dt
import importlib.util
import json
import sys
from pathlib import Path

sys.dont_write_bytecode = True
_spec = importlib.util.spec_from_file_location("r3", Path(__file__).resolve().parent / "ensaio_publicacao-r3.py")
r3 = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(r3)
r2b, r1, base, Parada, EstadoR1 = r3.r2b, r3.r1, r3.base, r3.Parada, r3.EstadoR1

r1.ANTIGA = "832fdfae243a7bde885e4627ef5ae999f860baf7"
r1.NOVA = "42940519c020c208b8d59d2011b4c9398e87e748"
r1.VOLTA = "1e2969951e466394aedcea6f76d575966b255316"
r1.QUANTAS = 10
r1.ESCRITAS = {
    "antiga": r1.ESCRITAS["antiga"] + [
        ("patch", "/tickets/{id}"), ("post", "/tasks"), ("post", "/harvest-records"), ("post", "/drying-shifts"),
        ("post", "/employees"), ("post", "/payroll/runs/{id}/reverse"), ("put", "/scales/{id}/open-tickets"),
        ("post", "/offsets/{id}/reverse"), ("patch", "/settlements/{id}")],
    "nova": [("post", "/offsets"), ("get", "/offsets")],
}
MOTIVO = r3.MOTIVO
ITENS = (
    "nova: encontro de R$ 600,00 feito, e um pequeno feito e desfeito",
    "nova: textos de 9.000 caracteres aceitos e gravados",
    "nova: tickets em andamento recebidos, com a hora na balança",
    "nova: as visões deixam o comprovante de devolução de fora e a trava dos tipos de baixa passa",
    "volta: o encontro segue igual no banco e as contas abrem com R$ 400,00 e zero em aberto",
    "volta: a baixa do encontro não se edita nem se remove",
    "volta: PERDIDO, a lista de encontros não existe e o encontro não se desfaz",
    "volta: textos de 9.000 caracteres lidos inteiros",
    "volta: tickets em andamento aceitos, sem atualizar a hora",
    "volta: as visões deixam o comprovante de devolução de fora e a trava dos tipos de baixa passa",
    "ida de novo: o encontro está na lista, se desfaz e as contas voltam ao que deviam",
    "ida de novo: textos inteiros",
    "ida de novo: a hora dos tickets em andamento volta a andar",
    "ida de novo: as visões deixam o comprovante de devolução de fora e a trava dos tipos de baixa passa",
)
(ENCONTRO, TEXTOS, TICKETS, VISOES, V_ENCONTRO, V_TRAVADO, V_PERDIDO, V_TEXTOS, V_TICKETS, V_VISOES,
 I_ENCONTRO, I_TEXTOS, I_TICKETS, I_VISOES) = ITENS


def texto_longo(nome):
    return f"Texto inventado de {nome}: ".ljust(9_000, "a")


class Estado(r3.Estado):
    respostas = base.Ensaio.respostas  # a mascara da 3 (trava do estoque) nao vale aqui

    def prepara(self):
        self.recusadas = set()
        EstadoR1.prepara(self)
        for passo, _, _ in self.passos:
            self.planeja(self.item(f"{passo}: totais de dinheiro e estoque iguais antes e depois da troca"))
        for nome in ITENS:
            self.planeja(self.item(nome))
        self.escreve()

    def sem_o_explicado(self, rota, corpo):
        """A volta e o codigo da r3 sobre o banco da r4: nenhuma diferenca e combinada de antemao."""
        return corpo

    # ---------- a prova do que falhou vai no proprio relatorio (o executor apaga os logs) ----------

    def evidencia(self):
        partes = []
        try:
            partes.append(f"eventos com erro (tipo, tentativas, erro, falhou em): " + str(self.sql(
                "SELECT event_type, attempts, left(last_error, 200), failed_at FROM outbox.events "
                "WHERE last_error IS NOT NULL ORDER BY failed_at DESC NULLS LAST LIMIT 3")))
            _, saida, erro = self.docker("logs", "--tail", "12", self.conteiner("api"), aceita_erro=True)
            partes.append("fim do log da api: " + " / ".join(l[:250] for l in (saida + erro).splitlines()[-12:]))
        except Exception as falha:
            partes.append(f"(não consegui guardar a evidência: {falha})")
        return " || ".join(partes)

    def registra(self, nome, certo, detalhe):
        if not certo:
            detalhe = f"{detalhe} || {self.evidencia()}"
        super().registra(nome, certo, detalhe)

    def encerra(self):
        if not self.limpo and self.pasta and str(self.fim or "").startswith("PAROU"):
            self.nota(f"{self.fim} || {self.evidencia()}")
        super().encerra()

    # ---------- o encontro ----------

    def abertos(self):
        e = self.empresas[0]
        return [self.api("GET", f"/titles/{t}", empresa=e)["open_amount"] for t in self.contas]

    def retrato_do_encontro(self):
        ids = ", ".join(f"'{t}'" for t in self.contas)
        uniao = " UNION ALL ".join(f"SELECT to_jsonb(t) AS x FROM {c}" for c in (
            f"finance.titles t WHERE t.id IN ({ids})", f"finance.installments t WHERE t.title_id IN ({ids})",
            f"finance.settlements t WHERE t.title_id IN ({ids})",
            "finance.offsets t WHERE t.id IN (SELECT offset_id FROM finance.settlements "
            f"WHERE title_id IN ({ids}))"))
        return self.sql(f"SELECT coalesce(jsonb_agg(x ORDER BY x::text), '[]')::text FROM ({uniao}) u")[0][0]

    def encontro(self, pagar, valor):
        e, receber = self.empresas[0], self.contas[0]
        lado = lambda t: {"title_id": t, "installment_number": 1,
                          "version": self.api("GET", f"/titles/{t}", empresa=e)["version"]}
        antes = {o for o, in self.sql("SELECT id FROM finance.offsets")}
        self.api("POST", "/offsets", {
            "purpose": "encontro", "amount": valor, "settled_on": self.hoje.isoformat(), "reason": MOTIVO,
            "receivable": lado(receber), "payable": lado(pagar)}, empresa=e)
        novos = [o for o, in self.sql("SELECT id FROM finance.offsets") if o not in antes]
        if len(novos) != 1:
            raise Parada(f"o encontro gravou {len(novos)} registros")
        return novos[0]

    def desfaz_encontro(self, encontro):
        e = self.empresas[0]
        versao = self.api("GET", f"/titles/{self.contas[0]}", empresa=e)["version"]
        self.api("POST", f"/offsets/{encontro}/reverse", {
            "reason": MOTIVO, "title_id": self.contas[0], "version": versao}, empresa=e)

    def grava_encontro(self):
        e = self.empresas[0]
        a = self.alvos[e]
        produtor = self.pessoa_nova("Produtor Exemplo", "producer", e)

        def conta(tipo, categoria, valor, nome):
            return self.api("POST", "/titles", {
                "kind": tipo, "partner_id": produtor, "category_id": categoria, "description": nome,
                "installments": [{"amount": valor, "due_on": self.prazo}], "confirm_duplicate": True}, empresa=e)["id"]

        self.contas = [conta("receivable", a["receita"], 100_000, "Venda inventada a receber"),
                       conta("payable", a["despesa"], 60_000, "Compra inventada a pagar"),
                       conta("payable", a["despesa"], 5_000, "Compra pequena inventada")]
        self.feito = self.encontro(self.contas[1], 60_000)
        self.desfaz_encontro(self.encontro(self.contas[2], 5_000))
        abertos = self.abertos()
        self.extras += [("/titles/{id}", f"/titles/{t}") for t in self.contas]
        self.retrato_feito = self.retrato_do_encontro()
        self.anota(ENCONTRO, abertos == [40_000, 0, 5_000], f"em aberto (receber, pagar, pequena): {abertos}")

    # ---------- textos longos ----------

    def grava_textos(self):
        """Uma fazenda nova para o que e de fazenda; o ticket e da primeira cerealista."""
        fazenda = self.api("POST", "/companies", {"name": "Fazenda Exemplo", "kind": "farm",
                                                  "document": "12.345.678/0001-95"})["id"]

        def cria(caminho, corpo):
            return self.api("POST", caminho, corpo, empresa=fazenda)

        hoje = self.hoje.isoformat()
        area = cria("/areas", {"name": "Área inventada"})["id"]
        tarefa = cria("/tasks", {"area_id": area, "title": "Tarefa inventada",
                                 "description": texto_longo("descrição"), "notes": texto_longo("anotação")})["id"]
        safra = cria("/harvests", {"name": "Safra inventada", "crop": "soybean",
                                   "starts_on": (self.hoje - dt.timedelta(days=90)).isoformat(),
                                   "ends_on": (self.hoje + dt.timedelta(days=90)).isoformat()})["id"]
        talhao = cria("/fields", {"name": "Talhão inventado", "area_m2": 1_000_000})["id"]
        plantio = cria("/plantings", {"field_id": talhao, "harvest_id": safra, "planted_area_m2": 1_000_000})["id"]
        colheita = cria("/harvest-records", {
            "planting_id": plantio, "harvested_on": hoje, "net_grams": 30_000_000, "final_grams": 30_000_000,
            "weight_confirmed": True, "ticket_code_confirmed": True, "notes": texto_longo("colheita")})["id"]
        secador = cria("/dryers", {"name": "Secador inventado"})["id"]
        turno = cria("/drying-shifts", {"date": hoje, "dryer_id": secador, "period": "day",
                                        "notes": texto_longo("secagem")})["id"]
        parceiro = self.pessoa_nova("Funcionário Exemplo", "employee", fazenda)
        despesa = cria("/categories", {"name": "Salários inventados", "kind": "expense"})["id"]
        funcionario = cria("/employees", {
            "partner_id": parceiro, "kind": "registered", "job_title": "Ajudante", "salary": 200_000,
            "salary_category_id": despesa, "previous_month_paid": False,
            "admitted_on": self.primeiro.isoformat(), "notes": texto_longo("funcionário")})["id"]
        rubrica = cria("/payroll/rubrics", {
            "code": "1", "description": "Salário inventado", "nature": "earning", "management_category": "salary",
            "in_inss_base": True, "in_fgts_base": True, "in_irrf_base": True})["id"]
        folha = cria("/payroll/runs", {
            "competence": self.primeiro.isoformat(), "run_type": "monthly",
            "reported": {"earnings": 200_000, "deductions": 0, "net": 200_000},
            "employees": [{"employee_id": funcionario, "job_title": "Ajudante", "base_salary": 200_000,
                           "monthly_hours": 22_000, "inss_base": 200_000, "fgts_base": 200_000,
                           "fgts_amount": 16_000, "irrf_base": 200_000,
                           "lines": [{"rubric_id": rubrica, "amount": 200_000}]}]})["id"]
        cria(f"/payroll/runs/{folha}/reverse", {"base_number": 1, "reason": texto_longo("estorno da folha")})
        e = self.empresas[0]
        ticket = self.alvos[e]["tickets"][0]
        self.api("PATCH", f"/tickets/{ticket}", {"tractor_plate": "DEF9G99", "weight_confirmed": True,
                                                 "reason": texto_longo("correção do ticket")}, empresa=e)
        self.lugares = (
            ("descrição", fazenda, [f"/tasks/{tarefa}", "/tasks"]),
            ("anotação", fazenda, [f"/tasks/{tarefa}", "/tasks"]),
            ("colheita", fazenda, [f"/harvest-records/{colheita}", "/harvest-records"]),
            ("secagem", fazenda, [f"/drying-shifts/{turno}", "/drying-shifts"]),
            ("funcionário", fazenda, [f"/employees/{funcionario}", "/employees"]),
            ("estorno da folha", fazenda, [f"/payroll/runs/{folha}", f"/payroll/runs/{folha}/versions"]),
            ("correção do ticket", e, [f"/tickets/{ticket}", "/change-records?per_page=100"]),
        )
        self.textos_gravados = self.le_textos()
        faltam = [nome for nome, (no_banco, _, _) in self.textos_gravados.items() if not no_banco]
        self.anota(TEXTOS, not faltam, f"sem o texto inteiro no banco: {faltam}" if faltam else "; ".join(
            f"{n}: {banco} linha(s), rotas {rotas}" for n, (banco, rotas, _) in self.textos_gravados.items()))

    def le_textos(self):
        """Por texto: em quantas linhas do banco esta inteiro, em quais rotas aparece inteiro, e o codigo de cada uma."""
        tabelas = [t for t, in self.sql(
            "SELECT schemaname || '.' || tablename FROM pg_tables WHERE schemaname IN "
            "('weighing', 'payroll', 'staff', 'farming', 'drying', 'tasks', 'audit')")]
        achado = {}
        for nome, empresa, rotas in self.lugares:
            texto = texto_longo(nome)
            banco = int(self.sql("SELECT sum(n) FROM (" + " UNION ALL ".join(
                f"SELECT count(*) AS n FROM {t} t WHERE position('{texto}' in to_jsonb(t)::text) > 0" for t in tabelas) + ") u")[0][0])
            codigos, com_texto = {}, []
            for rota in rotas:
                codigo, corpo = self.pede(empresa, "GET", rota)
                codigos[rota] = codigo
                if texto in json.dumps(corpo, ensure_ascii=False):
                    com_texto.append(rota)
            achado[nome] = (banco, com_texto, codigos)
        return achado

    def confere_textos(self, item):
        agora_, erros = self.le_textos(), []
        for nome, (banco, rotas, _) in self.textos_gravados.items():
            la_banco, la_rotas, codigos = agora_[nome]
            ruins = {r: c for r, c in codigos.items() if c != 200}
            if la_banco < banco or set(rotas) - set(la_rotas) or ruins:
                erros.append(f"{nome}: no banco {banco} -> {la_banco}; sem o texto em {sorted(set(rotas) - set(la_rotas))};"
                             f" respostas {ruins}")
        self.anota(item, not erros, "; ".join(erros) or "todos abertos, com o texto inteiro onde a r4 mostrava")

    # ---------- tickets em andamento ----------

    def relata(self):
        return self.pede(self.empresas[0], "PUT", f"/scales/{self.balanca}/open-tickets", {"tickets": [
            {"external_id": "ENSAIO-1", "situation": "weighing", "tractor_plate": "STU1V23",
             "gross_weight_kg": 30_000}]})

    def hora_dos_tickets(self):
        return self.sql(f"SELECT open_tickets_reported_at FROM weighing.scales WHERE id = '{self.balanca}'")[0][0]

    def grava_tickets(self):
        self.balanca = self.api("POST", "/scales", {"name": "Balança inventada", "responsible_user_id": self.pessoa},
                                empresa=self.empresas[0])["id"]
        codigo, corpo = self.relata()
        self.hora = self.hora_dos_tickets()
        self.anota(TICKETS, 200 <= codigo < 300 and self.hora != "", f"respondeu {codigo}; hora {self.hora!r}")

    # ---------- visoes e trava ----------

    def visoes(self, item):
        """Um comprovante de devolucao posto e desfeito na mesma transacao (nada fica gravado, nenhum arquivo)."""
        self.sql("SELECT finance.assert_offsets_checks_known()")
        baixa, titulo, empresa = self.sql(
            "SELECT s.id, s.title_id, s.company_id FROM finance.settlements s WHERE s.deleted_at IS NULL "
            "AND s.kind = 'payment' AND NOT EXISTS (SELECT 1 FROM finance.document_links l "
            "WHERE l.settlement_id = s.id) AND (SELECT count(*) FROM finance.settlements o WHERE o.title_id = s.title_id "
            "AND o.deleted_at IS NULL) = 1 ORDER BY s.id LIMIT 1")[0]
        documento = "00000000-0000-4000-8000-00000000d0c1"
        conta = (f"SELECT (SELECT count(*) FROM finance.document_counting_links WHERE document_id = '{documento}'), "
                 f"(SELECT count(*) FROM finance.payment_proof_balances WHERE document_id = '{documento}'), "
                 f"(SELECT count(*) FROM finance.titles_missing_receipt WHERE title_id = '{titulo}');")
        fora, dentro = self.sql(
            "BEGIN; INSERT INTO finance.documents (id, company_id, doc_type, created_by, created_at, updated_at, "
            f"refund) VALUES ('{documento}', '{empresa}', 'comprovante', '{self.pessoa}', now(), now(), true); "
            "INSERT INTO finance.document_links (id, company_id, document_id, doc_type, target, settlement_id, "
            f"linked_by, linked_at) VALUES (gen_random_uuid(), '{empresa}', '{documento}', 'comprovante', "
            f"'settlement', '{baixa}', '{self.pessoa}', now()); {conta} "
            f"UPDATE finance.documents SET refund = false WHERE id = '{documento}'; {conta} ROLLBACK;")
        self.anota(item, fora == ["0", "0", "1"] and dentro == ["1", "1", "0"],
                   f"(contam, saldo do comprovante, conta sem comprovante): devolução {fora}, comum {dentro}")

    # ---------- o que a nova grava ----------

    def grava_na_nova(self):
        self.prazo = self.alvos[self.empresas[0]]["comum"]["delivery_until"]
        self.tenta([ENCONTRO, V_ENCONTRO, V_TRAVADO, V_PERDIDO, I_ENCONTRO], self.grava_encontro)
        self.tenta([TEXTOS, V_TEXTOS, I_TEXTOS], self.grava_textos)
        self.tenta([TICKETS, V_TICKETS, I_TICKETS], self.grava_tickets)
        self.tenta([VISOES], lambda: self.visoes(VISOES))

    # ---------- a volta ----------

    def confere_volta(self):
        for nome, prova in ((V_ENCONTRO, self.volta_encontro), (V_TRAVADO, self.volta_travado),
                            (V_PERDIDO, self.volta_perdido), (V_TEXTOS, lambda: self.confere_textos(V_TEXTOS)),
                            (V_TICKETS, self.volta_tickets), (V_VISOES, lambda: self.visoes(V_VISOES))):
            if nome not in self.recusadas:
                self.tenta([nome], prova)

    def volta_encontro(self):
        abertos = self.abertos()
        igual = self.retrato_do_encontro() == self.retrato_feito
        self.anota(V_ENCONTRO, igual and abertos == [40_000, 0, 5_000],
                   f"linhas iguais: {igual}; em aberto {abertos}")

    def volta_travado(self):
        e, erros = self.empresas[0], []
        baixas = [b for b, in self.sql(f"SELECT id FROM finance.settlements WHERE offset_id = '{self.feito}'")]
        for baixa in baixas:
            erros += self.recusado("editar", "settlement_", lambda: self.pede(e, "PATCH", f"/settlements/{baixa}"))
            erros += self.recusado("remover", "offset_reason_required", lambda: self.pede(
                e, "DELETE", f"/settlements/{baixa}", {"reason": MOTIVO}))
        if len(baixas) != 2 or self.retrato_do_encontro() != self.retrato_feito:
            erros.append(f"{len(baixas)} baixa(s) do encontro, e as linhas mudaram ou faltam")
        self.anota(V_TRAVADO, not erros, "; ".join(erros) or "as duas baixas recusam editar e remover")

    def codigo_da_lista(self):
        return self.pede(self.empresas[0], "GET", "/offsets")[0]

    def volta_perdido(self):
        e = self.empresas[0]
        lista = self.codigo_da_lista()
        versao = self.api("GET", f"/titles/{self.contas[0]}", empresa=e)["version"]
        erros = self.recusado("desfazer o encontro", "not_found", lambda: self.pede(
            e, "POST", f"/offsets/{self.feito}/reverse", {"reason": MOTIVO, "version": versao}))
        self.anota(V_PERDIDO, lista in (404, 405) and not erros, f"a lista respondeu {lista}; " + "; ".join(erros))

    def volta_tickets(self):
        codigo, _ = self.relata()
        hora = self.hora_dos_tickets()
        self.anota(V_TICKETS, 200 <= codigo < 300 and hora == self.hora,
                   f"respondeu {codigo}; hora antes {self.hora}, depois {hora}")

    # ---------- ida de novo ----------

    def ida_encontro(self):
        e, erros = self.empresas[0], []
        if self.retrato_do_encontro() != self.retrato_feito:
            erros.append("as linhas do encontro mudaram na volta")
        codigo, corpo = self.pede(e, "GET", "/offsets?purpose=encontro")
        if codigo != 200 or self.feito not in json.dumps(corpo):
            erros.append(f"a lista respondeu {codigo} sem o encontro")
        self.desfaz_encontro(self.feito)
        abertos = self.abertos()
        if abertos != [100_000, 60_000, 5_000]:
            erros.append("os valores originais não voltaram")
        self.anota(I_ENCONTRO, not erros, "; ".join(erros) + f" em aberto {abertos}")

    def ida_tickets(self):
        codigo, _ = self.relata()
        hora = self.hora_dos_tickets()
        self.anota(I_TICKETS, 200 <= codigo < 300 and hora > self.hora,
                   f"respondeu {codigo}; hora antes {self.hora}, depois {hora}")

    def prova_recusa(self):
        # O ciclo chama isto com a nova no ar outra vez, antes de por a antiga pura.
        for nome, prova in ((I_ENCONTRO, self.ida_encontro), (I_TEXTOS, lambda: self.confere_textos(I_TEXTOS)),
                            (I_TICKETS, self.ida_tickets), (I_VISOES, lambda: self.visoes(I_VISOES))):
            if nome not in self.recusadas:
                self.tenta([nome], prova)
        EstadoR1.prova_recusa(self)


r1.Estado = Estado

if __name__ == "__main__":
    sys.exit(r1.principal())
