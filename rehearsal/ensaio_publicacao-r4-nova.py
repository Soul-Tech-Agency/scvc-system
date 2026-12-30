#!/usr/bin/env python3
"""Ensaio da publicacao 4 corrigida: r3 corrigida -> r4, volta e ida de novo. SO NA NUVEM.

Na raiz do repositorio, com ensaio_publicacao.py, -r1.py, -r2b.py, -r3.py, -r3-nova.py e -r4.py na mesma pasta:
  python3 ensaio_publicacao-r4-nova.py --pasta PASTA_NOVA
Roda o ensaio da 4 inteiro, com as versoes novas, os textos longos corrigidos e duas provas a mais.
Ver LEIA-r4-nova.md.
"""
import datetime as dt
import importlib.util
import json
import sys
from pathlib import Path

sys.dont_write_bytecode = True


def carrega(nome):
    spec = importlib.util.spec_from_file_location(nome, Path(__file__).resolve().parent / f"ensaio_publicacao-{nome}.py")
    modulo = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(modulo)
    return modulo


r4 = carrega("r4")
r3_nova = carrega("r3-nova")  # daqui saem so a prova da compra desfeita e a versao de partida
r1 = r4.r1

# Unico lugar das versoes da 4; a de partida e a nova da 3.
r1.ANTIGA = r3_nova.r1.NOVA
r1.NOVA = "80b2a99d8de2f57b7c68a2f33963764a0874de82"
r1.VOLTA = "be8bd3e9ec528dec945f4ef1529d036672f89ef6"
r1.QUANTAS = 10
V_DESPESAS = "volta: PERDIDO, o relatório de despesas mostra o encontro como permuta, com o pago igual"


class Montagem(r1.Montagem):
    def textos(self, arvore, servico):
        """Sem os caminhos de include_str!: o compilador os le e nenhum vai para o programa.

        A volta so tem de proprio, frente a antiga, oito deles, num modulo de teste: o ensaio pararia nas imagens.
        """
        tudo, codigo, marcas = super().textos(arvore, servico)
        return tudo, codigo, {marca for marca in marcas if not marca.startswith("../../../migrations/")}


class Estado(r3_nova.CompraDesfeita, r4.Estado):
    VOLTA_TEM_A_REGRA = True

    def prepara(self):
        super().prepara()
        self.planeja(self.item(V_DESPESAS))
        self.escreve()

    def sem_o_explicado(self, rota, corpo):
        """So o relatorio de despesas: a volta soma em offset_paid o que a r4 separa em encontro_paid."""
        if rota != "/finance/reports/expenses" or not isinstance(corpo, dict) or not isinstance(corpo.get("data"), dict):
            return super().sem_o_explicado(rota, corpo)
        corpo = json.loads(json.dumps(corpo))
        data = corpo["data"]
        for linha in (data["total"], data["personnel"], *data["categories"]):
            if linha:
                linha["offset_paid"] += linha["encontro_paid"]
        return corpo

    def grava_na_nova(self):
        super().grava_na_nova()
        self.tenta([V_DESPESAS], self.mede_despesas)

    def confere_volta(self):
        if V_DESPESAS not in self.recusadas:  # antes das outras: elas estornam baixas
            self.tenta([V_DESPESAS], self.volta_despesas)
        super().confere_volta()

    # ---------- o relatorio de despesas ----------

    def total_das_despesas(self):
        periodo = f"from={self.primeiro.isoformat()}&to={self.hoje.isoformat()}"
        return self.api("GET", f"/finance/reports/expenses?{periodo}", empresa=self.empresas[0])["total"]

    def mede_despesas(self):
        self.despesas = self.total_das_despesas()
        if self.despesas["encontro_paid"] != 60_000:
            raise r4.Parada(f"o encontro de R$ 600,00 devia estar em encontro_paid: {self.despesas}")

    def volta_despesas(self):
        antes, depois = self.despesas, self.total_das_despesas()
        certo = (depois["paid"] == antes["paid"] and "encontro_paid" not in depois
                 and depois["offset_paid"] == antes["offset_paid"] + 60_000)
        self.anota(V_DESPESAS, certo, "; ".join(
            f"{campo} {antes[campo]} -> {depois.get(campo, 'não existe')}"
            for campo in ("paid", "offset_paid", "encontro_paid")))

    # ---------- textos longos ----------

    def grava_textos(self):
        """O da r4, com o responsavel da tarefa e o secador na cerealista (fazenda nao tem secagem: responde 404)."""
        e = self.empresas[0]
        fazenda = self.api("POST", "/companies", {"name": "Fazenda Exemplo", "kind": "farm",
                                                  "document": "12.345.678/0001-95"})["id"]

        def cria(caminho, corpo):
            return self.api("POST", caminho, corpo, empresa=fazenda)

        hoje = self.hoje.isoformat()
        area = cria("/areas", {"name": "Área inventada"})["id"]
        tarefa = cria("/tasks", {"area_id": area, "title": "Tarefa inventada", "responsible_ids": [self.pessoa],
                                 "description": r4.texto_longo("descrição"), "notes": r4.texto_longo("anotação")})["id"]
        safra = cria("/harvests", {"name": "Safra inventada", "crop": "soybean",
                                   "starts_on": (self.hoje - dt.timedelta(days=90)).isoformat(),
                                   "ends_on": (self.hoje + dt.timedelta(days=90)).isoformat()})["id"]
        talhao = cria("/fields", {"name": "Talhão inventado", "area_m2": 1_000_000})["id"]
        plantio = cria("/plantings", {"field_id": talhao, "harvest_id": safra, "planted_area_m2": 1_000_000})["id"]
        colheita = cria("/harvest-records", {
            "planting_id": plantio, "harvested_on": hoje, "net_grams": 30_000_000, "final_grams": 30_000_000,
            "weight_confirmed": True, "ticket_code_confirmed": True, "notes": r4.texto_longo("colheita")})["id"]
        secador = self.api("POST", "/dryers", {"name": "Secador inventado"}, empresa=e)["id"]
        turno = self.api("POST", "/drying-shifts", {"date": hoje, "dryer_id": secador, "period": "day",
                                                    "notes": r4.texto_longo("secagem")}, empresa=e)["id"]
        parceiro = self.pessoa_nova("Funcionário Exemplo", "employee", fazenda)
        despesa = cria("/categories", {"name": "Salários inventados", "kind": "expense"})["id"]
        funcionario = cria("/employees", {
            "partner_id": parceiro, "kind": "registered", "job_title": "Ajudante", "salary": 200_000,
            "salary_category_id": despesa, "previous_month_paid": False,
            "admitted_on": self.primeiro.isoformat(), "notes": r4.texto_longo("funcionário")})["id"]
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
        cria(f"/payroll/runs/{folha}/reverse", {"base_number": 1, "reason": r4.texto_longo("estorno da folha")})
        ticket = self.alvos[e]["tickets"][0]
        self.api("PATCH", f"/tickets/{ticket}", {"tractor_plate": "DEF9G99", "weight_confirmed": True,
                                                 "reason": r4.texto_longo("correção do ticket")}, empresa=e)
        self.lugares = (
            ("descrição", fazenda, [f"/tasks/{tarefa}", "/tasks"]),
            ("anotação", fazenda, [f"/tasks/{tarefa}", "/tasks"]),
            ("colheita", fazenda, [f"/harvest-records/{colheita}", "/harvest-records"]),
            ("secagem", e, [f"/drying-shifts/{turno}", "/drying-shifts"]),
            ("funcionário", fazenda, [f"/employees/{funcionario}", "/employees"]),
            ("estorno da folha", fazenda, [f"/payroll/runs/{folha}", f"/payroll/runs/{folha}/versions"]),
            ("correção do ticket", e, [f"/tickets/{ticket}", "/change-records?per_page=100"]),
        )
        self.textos_gravados = self.le_textos()
        faltam = [nome for nome, (no_banco, _, _) in self.textos_gravados.items() if not no_banco]
        self.anota(r4.TEXTOS, not faltam, f"sem o texto inteiro no banco: {faltam}" if faltam else "; ".join(
            f"{n}: {banco} linha(s), rotas {rotas}" for n, (banco, rotas, _) in self.textos_gravados.items()))


r1.Montagem, r1.Estado = Montagem, Estado

if __name__ == "__main__":
    sys.exit(r1.principal())
