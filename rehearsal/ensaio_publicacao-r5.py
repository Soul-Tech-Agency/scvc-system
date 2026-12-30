#!/usr/bin/env python3
"""Ensaio da publicacao 5: r4 corrigida -> r5, volta e ida de novo. SO NA NUVEM.

Na raiz do repositorio, com ensaio_publicacao.py, -r1.py, -r2b.py, -r3.py, -r3-nova.py, -r4.py e -r4-nova.py
na mesma pasta deste arquivo:
  python3 ensaio_publicacao-r5.py --pasta PASTA_NOVA
Reusa os ensaios anteriores e troca so o que muda. Ver LEIA-r5.md.
"""
import datetime as dt
import importlib.util
import json
import sys
import traceback
import uuid
from pathlib import Path

sys.dont_write_bytecode = True
_spec = importlib.util.spec_from_file_location("r4-nova", Path(__file__).resolve().parent / "ensaio_publicacao-r4-nova.py")
r4_nova = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(r4_nova)
r4, r3_nova, r1 = r4_nova.r4, r4_nova.r3_nova, r4_nova.r1
Parada, MOTIVO, EstadoR1 = r4.Parada, r4.MOTIVO, r4.EstadoR1

# Unico lugar das versoes da 5; a de partida e a nova da 4.
r1.ANTIGA = r1.NOVA
r1.NOVA = "9e64f59ad0da761166cc5343d1616547c5ed7594"
r1.VOLTA = "90be8b80aa10f4691ae2f398dac670069125b722"  # o commit de volta-r5.patch em cima da ANTIGA
r1.QUANTAS = 5
r1.PADROES.update({
    ("weighing.tickets", "warns_heavy_weight"): False,
    ("weighing.ticket_stock", "without_harvest"): False,
})
r1.ESCRITAS = {
    "antiga": r1.ESCRITAS["antiga"] + r1.ESCRITAS["nova"] + [
        ("post", "/tickets"), ("post", "/titles/{id}/paid-by-other"), ("post", "/harvest-closings"),
        ("post", "/harvest-closings/{id}/reopen")],
    "nova": [("post", "/tickets/{id}/weight-check"), ("post", "/tickets/without-harvest")],
}
T = 1_000_000  # uma tonelada, em gramas
ITENS = (
    "nova: ticket da balança com 62 t entra no estoque e só fica marcado para conferir o peso",
    "nova: corrigir o peso acima de 100 t é recusado, e de 60 a 100 t pede confirmação",
    "nova: conta paga por outra pessoa só se acerta com a dívida dessa pessoa",
    "nova: a soja fecha com falta de entrada e sem sobra, e o milho fecha com sobra como antes",
    "nova: crédito do cliente e Sem safra desligados",
    "volta: tickets e fechamentos abrem iguais, menos o que só a r5 mostra",
    "volta: PERDIDO, a conferência de peso não existe, e o ticket novo entra sem marca e sem limite",
    "volta: PERDIDO, o acerto da conta paga por outra pessoa aparece com a loja, e não se faz outro",
    "volta: PERDIDO, fechar a soja proporia uma sobra de 12.100 kg que não existe",
    "ida de novo: a marca volta e o peso se confere; o ticket que entrou na volta fica sem marca",
    "ida de novo: o acerto volta a aparecer com quem pagou, e se desfaz",
    "ida de novo: a falta de entrada e as cargas recusadas voltam, e a soja fecha outra vez sem sobra",
)
(PESO, CORRECAO, ACERTO, SAFRAS, DESLIGADOS, V_ABREM, V_PESO, V_ACERTO, V_SOJA, I_PESO, I_ACERTO, I_SOJA) = ITENS


class Defeito(Exception):
    """Erro do proprio script, com o arquivo e a linha."""


def com_lugar(passo):
    def roda(*args, **kwargs):
        try:
            return passo(*args, **kwargs)
        except (Parada, Defeito):
            raise
        except Exception as erro:
            onde = [f"{Path(q.filename).name}:{q.lineno}" for q in traceback.extract_tb(erro.__traceback__)
                    if Path(q.filename).name.startswith("ensaio_publicacao")]
            raise Defeito(f"{type(erro).__name__}: {erro}, em {' > '.join(onde[-4:])}") from erro
    return roda


class R5(r4.Estado):
    """Usa as pecas da 4 (encontro, abertos, evidencia), e nao as provas dela: a 4 aqui e a versao antiga."""

    def prepara(self):
        self.recusadas, self.sem_data = set(), set()
        EstadoR1.prepara(self)
        for passo, _, _ in self.passos:
            self.planeja(self.item(f"{passo}: totais de dinheiro e estoque iguais antes e depois da troca"))
        for nome in ITENS:
            self.planeja(self.item(nome))
        self.escreve()

    def tenta(self, nomes, passo):
        return super().tenta(nomes, com_lugar(passo))

    def api(self, metodo, caminho, corpo=None, empresa=None, aceita=(200, 201), inteiro=False):
        """A de sempre; uma resposta aceita sem "data" para com a rota, o codigo e o corpo."""
        try:
            codigo, cabeca, veio = super().api(metodo, caminho, corpo, empresa, aceita, True)
        except json.JSONDecodeError as erro:
            raise Parada(f"{metodo} {caminho} respondeu um de {aceita}, mas não JSON: {erro.doc[:300]!r}")
        if inteiro:
            return codigo, cabeca, veio
        if not isinstance(veio, dict) or "data" not in veio:
            raise Parada(f"{metodo} {caminho} respondeu {codigo} sem data: {json.dumps(veio)[:300]}")
        return veio["data"]

    def abre_tudo(self):
        """Anota uma vez cada resposta sem "data", por rota, codigo e erro: so as abertas sao comparadas."""
        vieram = super().abre_tudo()
        for (_, endereco), (codigo, corpo) in vieram.items():
            if isinstance(corpo, dict) and "data" not in corpo:
                texto = json.dumps(corpo, ensure_ascii=False)[:300]
                if (chave := (self.modelos[endereco], codigo, texto)) not in self.sem_data:
                    self.sem_data.add(chave)
                    self.nota(f"sem data: GET {chave[0]} respondeu {codigo}: {texto}")
        return vieram

    def sem_o_explicado(self, rota, corpo):
        """So a conta paga por outra pessoa: a r4 nao oferece o encontro dela (LEIA-r5.md)."""
        if rota not in ("/titles/{id}", "/titles/{id}/encontro-candidates"):
            return corpo
        if not isinstance(corpo, dict) or "data" not in corpo:  # o 422 de uma conta que nao se acerta
            return corpo
        paga = self.contas[1]
        corpo = json.loads(json.dumps(corpo))
        if rota == "/titles/{id}":
            if corpo["data"]["id"] == paga:
                corpo["data"]["can_encontro"] = False
            return corpo
        ficam = [c for c in corpo["data"] if c["title_id"] != paga]
        corpo["meta"]["total"] -= len(corpo["data"]) - len(ficam)
        corpo["data"] = ficam
        return corpo

    def grava_na_nova(self):
        self.prazo = self.alvos[self.empresas[0]]["comum"]["delivery_until"]
        self.contas = [None, None, None]
        if self.tenta([PESO, CORRECAO, SAFRAS, V_ABREM, V_PESO, V_SOJA, I_PESO, I_SOJA], self.monta_companhia):
            self.tenta([PESO, CORRECAO, V_PESO, I_PESO], self.grava_pesos)
            self.tenta([SAFRAS, V_SOJA, I_SOJA], self.grava_safras)
        self.tenta([ACERTO, V_ACERTO, I_ACERTO], self.grava_acerto)
        self.tenta([DESLIGADOS], self.prova_desligados)
        if not {PESO, SAFRAS} & self.recusadas:
            self.tenta([V_ABREM], self.guarda_telas)

    def confere_volta(self):
        for nome, prova in ((V_ABREM, self.volta_telas), (V_PESO, self.volta_peso), (V_ACERTO, self.volta_acerto),
                            (V_SOJA, self.volta_soja)):
            if nome not in self.recusadas:
                self.tenta([nome], prova)

    def prova_recusa(self):
        # O ciclo chama isto com a nova no ar outra vez, antes de por a antiga pura.
        for nome, prova in ((I_PESO, self.ida_peso), (I_ACERTO, self.ida_acerto), (I_SOJA, self.ida_soja)):
            if nome not in self.recusadas:
                self.tenta([nome], prova)
        EstadoR1.prova_recusa(self)

    # ---------- uma companhia so para tickets da balanca e fechamentos ----------

    def monta_companhia(self):
        """Nova: as outras ja tem uma safra de soja no periodo, e fecha-la impediria os tickets do ensaio comum."""
        self.f = self.api("POST", "/companies", {"name": "Cerealista Ensaio Quatro", "kind": "grain_merchant",
                                                 "document": "11.666.777/0001-06"})["id"]
        f, dias = self.f, dt.timedelta(days=60)
        self.produtos, self.safras, self.fechados, self.carga = {}, {}, {}, 0
        for nome, cultura in (("Trigo inventado", "wheat"), ("Milho inventado", "corn"), ("Soja inventada", "soybean")):
            self.produtos[cultura] = self.api("POST", "/products", {
                "name": nome, "category": "grain", "subcategory": cultura, "unit": "kilogram"}, empresa=f)["id"]
        for nome, cultura in (("Milho a fechar", "corn"), ("Soja a fechar", "soybean")):
            self.safras[cultura] = self.api("POST", "/harvests", {
                "name": nome, "crop": cultura, "starts_on": (self.hoje - dias).isoformat(),
                "ends_on": (self.hoje + dias).isoformat()}, empresa=f)["id"]
            self.api("POST", "/movements", {
                "kind": "adjustment", "direction": "increase", "reason": "Contagem inventada",
                "lines": [{"product_id": self.produtos[cultura], "harvest_id": self.safras[cultura],
                           "quantity": 10 * T}]}, empresa=f)
        comprador = self.pessoa_nova("Comprador Exemplo", "customer", f)
        self.balanca = self.api("POST", "/scales", {"name": "Balança inventada", "responsible_user_id": self.pessoa},
                                empresa=f)["id"]
        # Os codigos da balanca ja ligados, por SQL: o ticket vai pela API e entra direto no estoque.
        self.sql("BEGIN; " + " ".join(
            "INSERT INTO weighing.product_aliases (id, company_id, scale_id, external_id, name, normalized_name, "
            f"product_id, created_at) VALUES ('{uuid.uuid4()}', '{f}', '{self.balanca}', '{cultura}', '{cultura}', "
            f"'{cultura}', '{produto}', now());" for cultura, produto in self.produtos.items())
            + " INSERT INTO weighing.participant_aliases (id, company_id, scale_id, partner_type, external_id, name, "
            f"normalized_name, partner_id, own_stock, created_at) VALUES ('{uuid.uuid4()}', '{f}', '{self.balanca}', "
            "'producer', 'casa', 'Estoque próprio', 'estoque proprio', NULL, true, now()), "
            f"('{uuid.uuid4()}', '{f}', '{self.balanca}', 'customer', 'comprador', 'Comprador Exemplo', "
            f"'comprador exemplo', '{comprador}', false, now()); COMMIT;")

    def balanca_manda(self, cultura, sentido, bruto):
        """O que o programa da balanca manda, com tara de 15 t. Cada carga tem numero e placa proprios."""
        self.carga += 1
        agora = dt.datetime.now(dt.timezone.utc)
        participantes = [{"partner_type": "producer", "external_id": "casa", "name": "Estoque próprio"}]
        if sentido == "outbound":
            participantes.append({"partner_type": "customer", "external_id": "comprador", "name": "Comprador Exemplo"})
        return self.api("POST", "/tickets", {
            "scale_id": self.balanca, "external_id": f"r5-{self.carga}", "scale_code": f"{7000 + self.carga}",
            "direction": sentido, "tare_weight_kg": 15_000, "gross_weight_kg": bruto,
            "first_weighing_at": (agora - dt.timedelta(minutes=30)).isoformat(),
            "second_weighing_at": (agora - dt.timedelta(minutes=20 - self.carga)).isoformat(),
            "tractor_plate": f"RST{self.carga}U23", "product": {"external_id": cultura, "name": cultura},
            "participants": participantes}, empresa=self.f)["id"]

    def ticket(self, qual):
        return self.api("GET", f"/tickets/{qual}", empresa=self.f)

    def espera_estoque(self, qual, situacao):
        veio = self.espera(180, f"o ticket {situacao} no estoque", lambda: (
            t if (t := self.ticket(qual))["stock_status"] == situacao else None))
        if situacao == "rejected" and veio["stock_rejection"] != "insufficient_stock":
            raise Parada(f"o ticket foi recusado por outro motivo: {veio['stock_rejection']}")
        return veio

    def corrige(self, qual, bruto, **mais):
        return self.pede(self.f, "PATCH", f"/tickets/{qual}", {"gross_weight_kg": bruto, "reason": MOTIVO, **mais})

    def no_banco(self, qual):
        """(marcado, peso conferido, peso bruto) da linha do ticket."""
        return self.sql("SELECT warns_heavy_weight, coalesce(weight_checked_kg::text, ''), gross_weight_kg "
                        f"FROM weighing.tickets WHERE id = '{qual}'")[0]

    def saldo(self, cultura):
        return int(self.sql("SELECT coalesce(sum(quantity), 0) FROM inventory.stock_balances "
                            f"WHERE product_id = '{self.produtos[cultura]}'")[0][0])

    # ---------- peso ----------

    def grava_pesos(self):
        # As saidas vem antes da entrada: recusadas por falta de saldo, e assim podem ser corrigidas.
        self.corrigido, self.leve = (self.balanca_manda("wheat", "outbound", bruto) for bruto in (61_000, 59_999))
        leve = [self.espera_estoque(t, "rejected") for t in (self.corrigido, self.leve)][1]
        self.pesado = self.balanca_manda("wheat", "inbound", 62_000)
        veio, erros = self.espera_estoque(self.pesado, "posted"), []
        if veio.get("weight_check") != {"checked": None} or self.no_banco(self.pesado) != ["t", "", "62000"]:
            erros.append(f"não ficou marcado: {veio.get('weight_check')}, {self.no_banco(self.pesado)}")
        if self.saldo("wheat") != 47 * T:
            erros.append(f"o saldo ficou {self.saldo('wheat')}, e não 47 t")
        if leve.get("weight_check") is not None:
            erros.append(f"o ticket de 59.999 kg foi marcado: {leve['weight_check']}")
        esperam = {t["id"] for t in self.api("GET", "/tickets?weight_check_waiting=true&per_page=100", empresa=self.f)}
        if esperam != {self.pesado, self.corrigido}:
            erros.append(f"{len(esperam)} ticket(s) na lista de peso para conferir, e não os dois de 60 t ou mais")
        self.anota(PESO, not erros, "; ".join(erros) or "62.000 kg lançados e marcados; 59.999 kg sem marca")

        erros = self.recusado("100.001 kg", '"field": "gross_weight_kg"', lambda: self.corrige(self.corrigido, 100_001))
        erros += self.recusado("100.001 kg confirmado", '"field": "gross_weight_kg"',
                               lambda: self.corrige(self.corrigido, 100_001, weight_confirmed=True))
        erros += self.recusado("70.000 kg sem confirmar", "weight_confirmation_required",
                               lambda: self.corrige(self.corrigido, 70_000))
        if self.no_banco(self.corrigido) != ["t", "", "61000"]:
            erros.append(f"uma recusa mudou o ticket: {self.no_banco(self.corrigido)}")
        codigo, resposta = self.corrige(self.corrigido, 70_000, weight_confirmed=True)
        if codigo != 200:
            erros.append(f"70.000 kg confirmado respondeu {codigo} {json.dumps(resposta)[:180]}")
        conferido = self.espera_estoque(self.corrigido, "rejected").get("weight_check") or {}
        if not conferido.get("checked") or self.no_banco(self.corrigido) != ["t", "70000", "70000"]:
            erros.append(f"a correção confirmada não conferiu o peso: {conferido}, {self.no_banco(self.corrigido)}")
        self.anota(CORRECAO, not erros, "; ".join(erros) or
                   "100.001 kg recusado; 70.000 kg pediu confirmação e, confirmado, ficou gravado e conferido")

    def volta_peso(self):
        erros = []
        codigo = self.pede(self.f, "POST", f"/tickets/{self.pesado}/weight-check", {"gross_weight_kg": 62_000})[0]
        if codigo not in (404, 405):
            erros.append(f"conferir o peso respondeu {codigo}")
        self.da_volta = self.balanca_manda("wheat", "outbound", 125_000)
        self.espera_estoque(self.da_volta, "rejected")
        erros += self.recusado("página aberta na r5, com weight_confirmed", '"field": "weight_confirmed"',
                               lambda: self.corrige(self.da_volta, 130_000, weight_confirmed=True))
        codigo, resposta = self.corrige(self.da_volta, 130_000)
        if codigo != 200:
            erros.append(f"corrigir para 130.000 kg respondeu {codigo} {json.dumps(resposta)[:180]}")
        self.espera_estoque(self.da_volta, "rejected")
        linhas = [self.no_banco(t) for t in (self.pesado, self.corrigido, self.da_volta)]
        if linhas != [["t", "", "62000"], ["t", "70000", "70000"], ["f", "", "130000"]]:
            erros.append(f"(marcado, conferido, bruto) no banco: {linhas}")
        self.anota(V_PESO, not erros, "; ".join(erros) or
                   "a marca e a conferência ficam guardadas sem aparecer; um ticket de 125.000 kg entrou sem marca e "
                   "foi corrigido à mão para 130.000 kg, sem limite nem confirmação")

    def ida_peso(self):
        erros = []
        if (veio := self.ticket(self.pesado).get("weight_check")) != {"checked": None}:
            erros.append(f"o de 62.000 kg devia esperar conferência: {veio}")
        if not (self.ticket(self.corrigido).get("weight_check") or {}).get("checked"):
            erros.append("a conferência do de 70.000 kg sumiu")
        if (veio := self.ticket(self.da_volta).get("weight_check")) is not None:
            erros.append(f"o que entrou na volta apareceu marcado: {veio}")
        codigo, resposta = self.pede(self.f, "POST", f"/tickets/{self.pesado}/weight-check", {"gross_weight_kg": 62_000})
        if codigo != 200 or self.no_banco(self.pesado) != ["t", "62000", "62000"]:
            erros.append(f"conferir respondeu {codigo} {json.dumps(resposta)[:180]}; {self.no_banco(self.pesado)}")
        self.anota(I_PESO, not erros, "; ".join(erros) or
                   "62.000 kg conferido agora; 70.000 kg segue conferido; os 130.000 kg da volta ficam sem marca")

    # ---------- fechamento de safra ----------

    def fecha(self, cultura, **escolha):
        return self.api("POST", "/harvest-closings", {
            "harvest_id": self.safras[cultura],
            "products": [{"product_id": self.produtos[cultura], **escolha}]}, empresa=self.f)["id"]

    def produto_do(self, caminho, cultura):
        """A linha do produto num fechamento ou numa previa. So ha um produto por safra aqui."""
        produtos = self.api("GET", caminho, empresa=self.f)["products"]
        if [p["product_id"] for p in produtos] != [self.produtos[cultura]]:
            raise Parada(f"{caminho.split('?')[0]} trouxe {len(produtos)} produto(s)")
        return produtos[0]

    def previa_da_soja(self):
        p = self.produto_do(f"/harvest-closings/preview?harvest_id={self.safras['soybean']}", "soybean")
        return p["surplus_quantity"], p.get("missing_quantity", "não existe")

    def grava_safras(self):
        # 10.000 kg em cada safra. Milho: saem 10.100. Soja: saem 10.100, e 12.000 que o dono deixa de fora.
        self.milho, self.soja, self.fora = (self.balanca_manda(*carga) for carga in (
            ("corn", "outbound", 25_100), ("soybean", "outbound", 25_100), ("soybean", "outbound", 27_000)))
        for carga in (self.milho, self.soja, self.fora):
            self.espera_estoque(carga, "rejected")
        erros = self.fecha_a_soja()
        self.fechados["corn"] = self.fecha("corn", surplus_price_per_sack=12_000)
        caminho = f"/harvest-closings/{self.fechados['corn']}"
        self.espera(180, "a sobra do milho no estoque", lambda: self.produto_do(
            caminho, "corn")["surplus_status"] == "recorded")
        self.espera_estoque(self.milho, "posted")
        p = self.produto_do(caminho, "corn")
        veio = (p["surplus_quantity"], p["surplus_value"], p["missing_quantity"],
                [(t["ticket_id"], t["refused"]) for t in p["tickets"]], self.saldo("corn"))
        if veio != (100_000, 20_000, None, [(self.milho, None)], 0):
            erros.append(f"milho (sobra, valor, falta, cargas, saldo): {veio}")
        erros += self.confere_a_soja()  # de novo, depois de o estoque ter respondido ao milho
        self.anota(SAFRAS, not erros, "; ".join(erros) or
                   "soja: faltam 100 kg de entrada, sem sobra, saldo igual, cargas de 10.100 e 12.000 kg com nome; "
                   "milho: sobra de 100 kg a R$ 200,00, carga lançada, saldo zero")

    def fecha_a_soja(self):
        self.fechados["soybean"] = self.fecha("soybean", excluded_ticket_ids=[self.fora])
        return self.confere_a_soja()

    def confere_a_soja(self):
        p = self.produto_do(f"/harvest-closings/{self.fechados['soybean']}", "soybean")
        veio = (p["surplus_quantity"], p["surplus_status"], p["missing_quantity"],
                {t["ticket_id"]: t["refused"] for t in p["tickets"]}, self.saldo("soybean"),
                [self.ticket(t)["stock_status"] for t in (self.soja, self.fora)])
        certo = (0, None, 100_000, {self.soja: "lacks_entry", self.fora: "left_out"}, 10 * T, ["rejected"] * 2)
        return [] if veio == certo else [f"soja (sobra, situação, falta, cargas, saldo, tickets): {veio}"]

    def volta_soja(self):
        codigo, resposta = self.pede(self.f, "POST", f"/harvest-closings/{self.fechados['soybean']}/reopen",
                                     {"reason": MOTIVO})
        if codigo != 200:
            raise Parada(f"reabrir a safra respondeu {codigo} {json.dumps(resposta)[:180]}")
        previa, saldo = self.previa_da_soja(), self.saldo("soybean")  # so a previa: fechar gravaria a sobra
        self.anota(V_SOJA, previa == (12_100_000, "não existe") and saldo == 10 * T,
                   f"(sobra, falta) na prévia da volta: {previa}; saldo {saldo}. Não fechar soja na volta")

    def ida_soja(self):
        erros = self.confere_a_soja()
        if (previa := self.previa_da_soja()) != (0, 12_100_000):
            erros.append(f"(sobra, falta) na prévia: {previa}")
        erros += self.fecha_a_soja()
        self.anota(I_SOJA, not erros, "; ".join(erros) or
                   "o fechamento reaberto na volta mostra de novo os 100 kg e as duas cargas; fechada outra vez, igual")

    # ---------- as telas de tickets e fechamentos na volta ----------

    def le_telas(self):
        caminhos = [f"/tickets/{t}" for t in (self.pesado, self.corrigido, self.leve, self.milho, self.soja, self.fora)]
        caminhos += [f"/harvest-closings/{i}" for i in self.fechados.values()]
        caminhos += [f"/harvest-closings?harvest_id={i}" for i in self.safras.values()]
        return {c: self.api("GET", c, empresa=self.f) for c in caminhos}

    def guarda_telas(self):
        self.telas = self.le_telas()

    def volta_telas(self):
        """Some da volta so o que a r5 criou: os quatro campos, e as cargas recusadas do fechamento da soja."""
        erros, sumiram = [], set()
        for caminho, na_volta in self.le_telas().items():
            na_nova = json.loads(json.dumps(self.telas[caminho]))
            if caminho.startswith("/harvest-closings"):
                for fechamento in na_nova if isinstance(na_nova, list) else [na_nova]:
                    for produto in fechamento["products"]:
                        produto["tickets"] = [t for t in produto["tickets"] if t["refused"] is None]
            erros += [f"{caminho.split('/')[1]}: {d}" for d in self.diferencas(na_volta, na_nova)]
            faltas = self.diferencas(na_nova, na_volta)
            sumiram |= {d.split(".")[-1].removesuffix(" sumiu") for d in faltas if d.endswith(" sumiu")}
        if fora := sumiram - {"weight_check", "without_harvest", "missing_quantity", "refused"}:
            erros.append(f"sumiram também {sorted(fora)}")
        self.anota(V_ABREM, not erros, "; ".join(erros[:8]) or
                   f"seis tickets e dois fechamentos iguais; não aparecem: {', '.join(sorted(sumiram))}, e as cargas "
                   "de 10.100 e 12.000 kg no fechamento da soja")

    # ---------- a conta paga por outra pessoa ----------

    def lado(self, conta):
        return {"title_id": conta, "installment_number": 1,
                "version": self.api("GET", f"/titles/{conta}", empresa=self.empresas[0])["version"]}

    def pede_acerto(self, receber, valor):
        return self.pede(self.empresas[0], "POST", "/offsets", {
            "purpose": "encontro", "amount": valor, "settled_on": self.hoje.isoformat(), "reason": MOTIVO,
            "receivable": self.lado(receber), "payable": self.lado(self.contas[1])})

    def com_quem(self):
        """Com quem a lista mostra o acerto, e se o filtro por quem pagou o acha."""
        e = self.empresas[0]
        lista = self.api("GET", "/offsets?purpose=encontro&per_page=100", empresa=e)
        filtrada = self.api("GET", f"/offsets?purpose=encontro&per_page=100&partner_id={self.quem_pagou}", empresa=e)
        return ([linha["partner_id"] for linha in lista if linha["offset_id"] == self.feito],
                self.feito in [linha["offset_id"] for linha in filtrada])

    def candidatas(self):
        return self.pede(self.empresas[0], "GET", f"/titles/{self.contas[1]}/encontro-candidates?per_page=100")

    def grava_acerto(self):
        e = self.empresas[0]
        a = self.alvos[e]
        self.loja = self.pessoa_nova("Loja Exemplo", "supplier", e)
        self.quem_pagou = self.pessoa_nova("Pessoa Exemplo", "customer", e)

        def conta(tipo, quem, categoria, valor, nome):
            return self.api("POST", "/titles", {
                "kind": tipo, "partner_id": quem, "category_id": categoria, "description": nome,
                "installments": [{"amount": valor, "due_on": self.prazo}], "confirm_duplicate": True}, empresa=e)["id"]

        self.contas = [conta("receivable", self.quem_pagou, a["receita"], 100_000, "Dívida inventada de quem pagou"),
                       conta("payable", self.loja, a["despesa"], 60_000, "Compra inventada na loja"),
                       conta("receivable", self.loja, a["receita"], 100_000, "Dívida inventada da loja")]
        paga = self.contas[1]
        self.api("POST", f"/titles/{paga}/paid-by-other", {
            "installment_number": 1, "paid_on": self.hoje.isoformat(), "reimburse": True,
            "partner_id": self.quem_pagou, "version": self.lado(paga)["version"]}, empresa=e)
        erros = self.recusado("acertar com a dívida da loja", "encontro_partner_mismatch",
                              lambda: self.pede_acerto(self.contas[2], 45_000))
        self.feito = self.encontro(paga, 45_000)
        self.pequeno = self.encontro(paga, 5_000)
        if (abertos := self.abertos()) != [50_000, 10_000, 100_000]:
            erros.append(f"em aberto (quem pagou, conta paga, loja): {abertos}")
        if (veio := self.com_quem()) != ([self.quem_pagou], True):
            erros.append(f"a lista não mostra o acerto com quem pagou: {veio}")
        self.extras += [("/titles/{id}", f"/titles/{t}") for t in self.contas]
        # A volta recusa esta rota so para esta conta (volta_acerto prova o codigo): nao e rota que deixou de abrir.
        self.na_antiga[0, f"/titles/{paga}/encontro-candidates?per_page=100"] = (422, None)
        self.anota(ACERTO, not erros, "; ".join(erros) or
                   "recusado com a loja; R$ 450,00 e R$ 50,00 acertados com quem pagou")

    def volta_acerto(self):
        # A conta da loja recebeu R$ 10,00 (prova_desligados): so as duas do acerto valem aqui.
        erros = [] if self.abertos()[:2] == [50_000, 10_000] else [f"em aberto: {self.abertos()}"]
        if (veio := self.com_quem()) != ([self.loja], False):
            erros.append(f"a lista devia mostrar a loja, e o filtro por quem pagou não achar: {veio}")
        erros += self.recusado("acerto novo", "title_has_reimbursement", lambda: self.pede_acerto(self.contas[0], 1_000))
        codigo, resposta = self.candidatas()
        if codigo != 422 or "title_has_reimbursement" not in json.dumps(resposta):
            erros.append(f"as contas para acertar responderam {codigo} {json.dumps(resposta)[:180]}")
        self.desfaz_encontro(self.pequeno)
        if (abertos := self.abertos()[:2]) != [55_000, 15_000]:
            erros.append(f"desfeito o de R$ 50,00, em aberto: {abertos}")
        self.anota(V_ACERTO, not erros, "; ".join(erros) or
                   "valores iguais; a lista troca quem pagou pela loja; acerto novo recusado; desfazer funciona")

    def ida_acerto(self):
        erros = []
        if (veio := self.com_quem()) != ([self.quem_pagou], True):
            erros.append(f"a lista não voltou a mostrar quem pagou: {veio}")
        if (codigo := self.candidatas()[0]) != 200:
            erros.append(f"as contas para acertar responderam {codigo}")
        self.desfaz_encontro(self.feito)
        if (abertos := self.abertos()[:2]) != [100_000, 60_000]:
            erros.append(f"os valores originais não voltaram: {abertos}")
        self.anota(I_ACERTO, not erros, "; ".join(erros) or "a lista mostra quem pagou; desfeito, nada ficou acertado")

    # ---------- o que vai desligado ----------

    def prova_desligados(self):
        baixa = self.paga_hoje(self.contas[2], 1_000)
        erros = self.recusado("deixar como crédito", "customer_credit_unavailable", lambda: self.pede(
            self.empresas[0], "DELETE", f"/settlements/{baixa}",
            {"reason": MOTIVO, "to_correct": False, "keep_as_credit": True}))
        erros += self.recusado("Sem safra", "without_harvest_unavailable", lambda: self.pede(
            self.f, "POST", "/tickets/without-harvest", {"ticket_ids": [self.leve], "without_harvest": True}))
        gravados = self.sql("SELECT (SELECT count(*) FROM finance.partner_credits), "
                            "(SELECT count(*) FROM weighing.ticket_stock WHERE without_harvest)")[0]
        if gravados != ["0", "0"]:
            erros.append(f"(créditos, tickets sem safra) gravados: {gravados}")
        self.anota(DESLIGADOS, not erros, "; ".join(erros) or "os dois recusados, e nada gravado")


class Estado(r3_nova.CompraDesfeita, R5):
    VOLTA_TEM_A_REGRA = True


r1.Estado = Estado
for dono, passos in ((r1.Montagem, ("prepara", "escolhe_versoes", "extrai", "confere_fontes", "constroi",
                                    "confere_imagens", "limpa")), (Estado, ("prepara", "ciclo", "limpa"))):
    for nome in passos:
        setattr(dono, nome, com_lugar(getattr(dono, nome)))

if __name__ == "__main__":
    sys.exit(r1.principal())
