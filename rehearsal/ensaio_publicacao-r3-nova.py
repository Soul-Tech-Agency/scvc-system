#!/usr/bin/env python3
"""Ensaio da publicacao 3 corrigida: r2b -> r3, volta e ida de novo. SO NA NUVEM.

Na raiz do repositorio, com ensaio_publicacao.py, -r1.py, -r2b.py e -r3.py na mesma pasta deste arquivo:
  python3 ensaio_publicacao-r3-nova.py --pasta PASTA_NOVA
Roda o ensaio da 3 inteiro, com as versoes novas e a prova da conta de compra desfeita. Ver LEIA-r3-nova.md.
"""
import importlib.util
import json
import sys
from pathlib import Path

sys.dont_write_bytecode = True
_spec = importlib.util.spec_from_file_location("r3", Path(__file__).resolve().parent / "ensaio_publicacao-r3.py")
r3 = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(r3)
r1, MOTIVO = r3.r1, r3.MOTIVO

# Unico lugar das versoes da 3: o workflow e o ensaio da 4 (que parte da NOVA daqui) as leem deste arquivo.
r1.ANTIGA = "45d17c58356c5c79a694e949a4ab463b868482f2"
r1.NOVA = "eb910f843e2c537bf570a52725ae4191c962b6dd"
r1.VOLTA = "aeb70cbd19c6f598c2cc0e1bf713457c40376897"
r1.QUANTAS = 6
ITENS = (
    "nova: na conta de compra desfeita, Corrigir e estornar sem to_correct são recusados antes de estornar, e com "
    "to_correct falso estorna",
    "volta: as páginas que ainda mandam to_correct conseguem estornar",
)
DESFEITA, V_DESFEITA = ITENS
CORRIGIR = "correction_of_undone_operation"


class CompraDesfeita:
    """A regra nova do estorno. Usada tambem pelo ensaio da 4, por cima do Estado de cada um."""
    VOLTA_TEM_A_REGRA = False  # a volta da 3 aceita to_correct e nao olha; a da 4 tem a regra inteira

    def prepara(self):
        super().prepara()
        for nome in ITENS:
            self.planeja(self.item(nome))
        self.escreve()

    def grava_na_nova(self):
        super().grava_na_nova()
        self.tenta([DESFEITA, V_DESFEITA], self.grava_desfeita)

    def confere_volta(self):
        super().confere_volta()
        if V_DESFEITA not in self.recusadas:
            self.tenta([V_DESFEITA], self.volta_desfeita)

    # ---------- pecas ----------

    def paga_hoje(self, titulo, valor):
        e = self.empresas[0]
        return self.api("POST", "/settlements", {
            "title_id": titulo, "version": self.api("GET", f"/titles/{titulo}", empresa=e)["version"],
            "installment_number": 1, "account_id": self.conta_de(e, "Caixa Ensaio"), "amount": valor,
            "settled_on": self.hoje.isoformat()}, empresa=e)["id"]

    def retrato_da_conta(self, titulo):
        """A conta, as parcelas, as baixas e os movimentos de conta delas, com o que ja foi estornado."""
        uniao = " UNION ALL ".join(f"SELECT to_jsonb(t) AS x FROM {c}" for c in (
            f"finance.titles t WHERE t.id = '{titulo}'", f"finance.installments t WHERE t.title_id = '{titulo}'",
            f"finance.settlements t WHERE t.title_id = '{titulo}'",
            "finance.transactions t WHERE t.origin = 'settlement' AND t.origin_id IN "
            f"(SELECT id FROM finance.settlements WHERE title_id = '{titulo}')"))
        return self.sql(f"SELECT coalesce(jsonb_agg(x ORDER BY x::text), '[]')::text FROM ({uniao}) u")[0][0]

    def situacao(self, titulo):
        """(encerrada pelo estorno da operacao, quanto da conta esta baixado)."""
        encerrada, baixado = self.sql(
            "SELECT t.reversed_by_offset_id IS NOT NULL, (SELECT sum(i.settled) FROM finance.installments i "
            f"WHERE i.title_id = t.id) FROM finance.titles t WHERE t.id = '{titulo}'")[0]
        return encerrada == "t", int(baixado)

    def pede_estorno(self, baixa, resposta):
        return self.pede(self.empresas[0], "DELETE", f"/settlements/{baixa}", {"reason": MOTIVO, **resposta})

    def recusas(self, baixa):
        """O primeiro passo do Corrigir e o estorno de uma pagina antiga: recusados, com a conta igual linha a linha."""
        erros, antes = [], self.retrato_da_conta(self.desfeita)
        erros += self.recusado("Corrigir", CORRIGIR, lambda: self.pede_estorno(baixa, {"to_correct": True}))
        erros += self.recusado("estornar sem to_correct", '"field": "to_correct"',
                               lambda: self.pede_estorno(baixa, {}))
        if self.retrato_da_conta(self.desfeita) != antes:
            erros.append("uma recusa mudou a conta, a baixa ou o movimento")
        return erros

    def estorna(self, nome, baixa, to_correct):
        codigo, corpo = self.pede_estorno(baixa, {"to_correct": to_correct})
        ficou = self.sql("SELECT s.deleted_at IS NOT NULL, (SELECT count(*) FROM finance.transactions t WHERE "
                         "t.origin = 'settlement' AND t.origin_id = s.id AND t.deleted_at IS NULL) "
                         f"FROM finance.settlements s WHERE s.id = '{baixa}'")
        if codigo == 200 and ficou == [["t", "0"]]:
            return []
        return [f"{nome}: respondeu {codigo} {json.dumps(corpo)[:180]}; (estornada, movimentos vivos) {ficou}"]

    # ---------- provas ----------

    def grava_desfeita(self):
        e = self.empresas[0]
        compra, self.comum = self.alvos[e]["compra"], self.alvos[e]["titulo"]
        self.desfeita = self.api("GET", f"/titles?origin=purchase&origin_id={compra}", empresa=e)[0]["id"]
        self.pagas = [self.paga_hoje(self.desfeita, valor) for valor in (1_000, 1_100, 1_200)]
        self.pagas_comuns = [self.paga_hoje(self.comum, valor) for valor in (500, 600)]
        # Por SQL: a API ja nao desfaz compra paga; as que existem vem de versoes antigas ou de um evento recusado.
        self.sql(f"UPDATE finance.purchases SET status = 'reverted' WHERE id = '{compra}'")
        erros = self.recusas(self.pagas[0])
        erros += self.estorna("estornar com to_correct falso", self.pagas[0], False)
        if (veio := self.situacao(self.desfeita)) != (False, 2_300):
            erros.append(f"com duas baixas a conta devia seguir aberta com 2300 baixados: {veio}")
        self.anota(DESFEITA, not erros, "; ".join(erros) or
                   "as duas recusas não mudaram nada; o estorno tirou só a baixa pedida e o movimento dela")

    def volta_desfeita(self):
        _, segunda, terceira = self.pagas
        erros = self.recusas(segunda) if self.VOLTA_TEM_A_REGRA else []
        erros += self.estorna("conta de compra desfeita", segunda, not self.VOLTA_TEM_A_REGRA)
        erros += self.estorna("última baixa da compra desfeita, com falso", terceira, False)
        encerrada, baixado = self.situacao(self.desfeita)
        if encerrada != self.VOLTA_TEM_A_REGRA or (not encerrada and baixado):
            erros.append(f"sem baixas, a conta ficou (encerrada, baixado) = {(encerrada, baixado)}")
        for baixa, to_correct in zip(self.pagas_comuns, (True, False)):
            erros += self.estorna(f"conta comum, to_correct {to_correct}", baixa, to_correct)
        if (veio := self.situacao(self.comum)) != (False, 0):
            erros.append(f"a conta comum devia voltar a aberta e sem baixa: {veio}")
        self.anota(V_DESFEITA, not erros, "; ".join(erros) or
                   ("a volta tem a mesma regra, e a conta desfeita se encerrou" if encerrada else
                    "a volta aceita to_correct e não olha; a conta desfeita ficou aberta, sem baixa"))


class Estado(CompraDesfeita, r3.Estado):
    pass


r1.Estado = Estado

if __name__ == "__main__":
    sys.exit(r1.principal())
