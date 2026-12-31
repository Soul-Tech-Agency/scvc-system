#!/usr/bin/env python3
"""Ensaio 7: a versao no ar -> a mais nova, a volta preparada e a ida de novo. SO NA NUVEM.

  python3 ensaio_publicacao-r7.py --antiga A --nova N --volta V --pasta PASTA_NOVA
  python3 ensaio_publicacao-r7.py --autoteste

Cada versao e um SHA, um branch ou o nome curto de uma ref de refs/maestro. Ver LEIA-r7.md.
"""
import argparse
import datetime as dt
import hashlib
import hmac
import importlib.util
import json
import re
import subprocess
import sys
import time
import uuid
from pathlib import Path

sys.dont_write_bytecode = True
_aqui = Path(__file__).resolve().parent
_r5 = next((p for p in (_aqui / "ensaio_publicacao-r5.py", _aqui / "final-1230" / "ensaio_publicacao-r5.py")
            if p.is_file()), None)
_spec = importlib.util.spec_from_file_location("r5", _r5)
r5 = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(r5)
r4, r1, base = r5.r4, r5.r1, r5.r1.base
Parada, MOTIVO, EstadoR1, com_lugar = r5.Parada, r5.MOTIVO, r5.EstadoR1, r5.com_lugar
T = r5.T
SACA = 60_000  # gramas
GERENCIA = "manual_ticket:manage"
VINCULADO = "linked_ticket:manage"
# So a nova oferece estas na API. A volta nao as conhece: la ninguem as recebe, e quem ja tem continua com elas.
SO_DA_NOVA = (GERENCIA, VINCULADO, "salary:read", "title_without_salary:read")

ANTIGA = "53e2467f23ed5d46010dc91ffa304d75de8517a4"
NOVA = "1e14851d70dd630845986b50dc2b52d2920182d3"
VOLTA = "cde83929d816ad687d06b583e2b39a787547e111"

# ---------- o que nunca se imprime ----------

_CAMPOS = (r"name|[a-z_]+_name|email|phone|document|[a-z_]+_document|contact|holder|[a-z_]*plates?"
           r"|password|token|access_token|refresh_token|code_hash")
PESSOAL = tuple((re.compile(padrao), troca) for padrao, troca in (
    (rf"""((["'])(?:{_CAMPOS})\2\s*:\s*(["']))(?:(?!\3).)*""", r"\1***"),
    (r"[\w.+-]+@[\w-]+(\.[\w-]+)+", "***@***"),
    (r"\b\d{3}\.\d{3}\.\d{3}-\d{2}\b|\b\d{2}\.\d{3}\.\d{3}/\d{4}-\d{2}\b", "***"),
    (r"\(\d{2}\)\s?\d{4,5}-\d{4}", "***"),
    (r"\beyJ[\w-]+\.[\w-]+\.[\w-]+|(?<=Bearer )\S+|(?<=session=)[^;\s\"']+", "***"),
    (r"\b[A-Z]{3}-?\d[A-Z0-9]\d{2}\b", "***"),
))


def sem_pessoal(texto):
    for padrao, troca in PESSOAL:
        texto = padrao.sub(troca, texto)
    return texto


_esconde = base.Ensaio.esconde
base.Ensaio.esconde = lambda self, texto: sem_pessoal(_esconde(self, texto))

# ---------- o que se le das refs ----------


def git(*partes):
    return subprocess.run(["git", *partes], capture_output=True, text=True)


def resolve(texto):
    for nome in (texto, f"refs/maestro/{texto}", f"refs/remotes/origin/{texto}"):
        feito = git("rev-parse", "--verify", "--quiet", "--end-of-options", nome + "^{commit}")
        if feito.returncode == 0:
            return feito.stdout.strip()
    sys.exit(f"não achei a versão {texto} no repositório")


def quantas_migrations(ref):
    linhas = git("ls-tree", "-r", "--name-only", ref, "--", "backend").stdout.splitlines()
    return sum(bool(base.MIGRATION.match(linha)) for linha in linhas)


INTERRUPTOR = re.compile(r"const ([A-Z0-9_]+_(?:ACTIVE|OPEN|OFFERED))\s*:\s*(?:bool|boolean)\s*=\s*([^;]+);")


def interruptores(linhas):
    """{nome: "ligado" | "desligado"}. Ligado se alguma definicao diz true; a que le o ambiente nao conta."""
    achados = {}
    for nome, valor in INTERRUPTOR.findall(linhas):
        achados.setdefault(nome, set()).add(valor.strip())
    return {nome: "ligado" if "true" in v else "desligado" if "false" in v else "lido do ambiente"
            for nome, v in achados.items()}


COLUNA = re.compile(r"ADD COLUMN\s+(?:IF NOT EXISTS\s+)?(\w+)[^,;]*?\bDEFAULT\s+(false|true|-?\d+|'[^']*')", re.I)


def padroes(sql):
    """{(tabela, coluna): valor} das colunas novas que ja nascem preenchidas."""
    achados = {}
    for comando in re.sub(r"--[^\n]*", "", sql).split(";"):
        tabela = re.match(r"\s*ALTER TABLE\s+(?:IF EXISTS\s+|ONLY\s+)?(\w+\.\w+)", comando, re.I)
        for coluna, texto in COLUNA.findall(comando) if tabela else ():
            texto = texto.strip("'")
            try:
                achados[tabela[1], coluna] = json.loads(texto.lower())
            except ValueError:
                achados[tabela[1], coluna] = texto
    return achados


def sql_novo(antiga, nova):
    novas = git("diff", "--name-only", "--diff-filter=A", antiga, nova, "--", "*.up.sql").stdout.split()
    return ";".join(git("show", f"{nova}:{arquivo}").stdout for arquivo in novas)


CONCORRENTE = re.compile(r"CREATE (?:UNIQUE )?INDEX CONCURRENTLY (?:IF NOT EXISTS )?(\w+)")


# ---------- os itens ----------

ESPERAS = (
    "espera 1: saída para cliente com evento por enviar vira uma venda",
    "espera 2: saída com evento falhado segue falhada, e o requeue-failed gera uma venda",
    "espera 3: saída do produtor além do saldo, evento no formato antigo, vira uma retirada cobrada inteira",
    "espera 4: ticket manual com pedido de estoque por enviar vira um movimento",
    "espera 5: ticket da balança com produto desconhecido segue aguardando e, ligado, entra uma vez",
    "espera 6: fechamento do milho com sobra pedida grava a sobra uma vez e lança a carga recusada",
    "espera 7: rascunho de formulário com a mesma definição e row_version",
    "espera 8: conta de R$ 1.000,00 com R$ 400,00 baixados com o mesmo valor em aberto",
    "espera 9: membro com as mesmas permissões: contas 200, caixas 403, e ainda digita movimento",
)
NOVOS = (
    "nova: retirada de 30 t com 24 t de saldo, taxa só no coberto, e Não cobrar feito, desfeito e outro deixado",
    "nova: ticket manual com descontos digitados entra no estoque",
    "nova: membro recebe manual_ticket:manage, e diarista entra com setor",
    "nova: soja fecha com falta de entrada, reabre, e fecha com sobra técnica; sem escolha é recusado",
    "nova: compra e retirada digitadas na safra fechada são recusadas sem gravar",
    "nova: tarefa só com título",
    "nova: os índices criados sem travar a tabela existem e valem",
    "nova: a marca de umidade nos tickets já recebidos só grava com os dois números certos",
    "nova: desfazer compra de safra fechada é recusado sem gravar",
    "nova: o mês do imposto de uma compra é simulado e corrigido sem mudar dinheiro",
    "nova: convite para o ponto fica registrado",
    "nova: compra acima do saldo, aceita na antiga, é recusada sem gravar, e a antiga continua igual",
    "volta: o que foi aberto na nova, na terceira companhia e na fazenda, abre",
    "volta: a taxa de R$ 2,50 cobra só a parte coberta da retirada",
    "volta: o Não cobrar não existe (404) e o movimento dele não se estorna",
    "volta: peso do ticket com descontos recusado, placa aceita, manual_discounts é 400",
    "volta: editar o membro mantém manual_ticket:manage",
    "volta: tarefa editada continua sem área, e lista, página e resumo do mês abrem",
    "volta: milho já fechado: prévia recusada (harvest_already_closed), o fechamento abre e nada é gravado",
    "volta: conta de pagamento cadastrada",
    "volta: excluir o funcionário convidado para o ponto funciona",
    "ida de novo: o que esperava continua contado uma vez",
    "ida de novo: o Não cobrar deixado se desfaz",
    "ida de novo: a tarefa segue sem área, com o título da volta",
    "ida de novo: a conta de pagamento da volta aparece nas mudanças",
)
(RETIRADA, DESCONTOS, MEMBRO, SOJA, FECHADA, TAREFA, INDICES, UMIDADE, DESFEITA, IMPOSTO, CONVITE, ACIMA,
 V_ABREM, V_TAXA, V_PERDAO, V_TICKET, V_MEMBRO, V_TAREFA, V_MILHO, V_CONTA, V_CONVITE,
 I_ESPERA, I_PERDAO, I_TAREFA, I_CONTA) = NOVOS
# Interruptores com prova escrita aqui; so rodam quando estao desligados na nova.
PROVAS_DESLIGADO = {
    "CONTRACT_ADVANCE_ACTIVE": ("contract_advance_unavailable", "off_adiantamento"),
    "CUSTOMER_CREDIT_ACTIVE": ("customer_credit_unavailable", "off_credito"),
    "GRAIN_DEBT_CHARGE_REVERSAL_ACTIVE": ("grain_debt_charge_reversal_unavailable", "off_estorno_cobranca"),
    "WITHOUT_HARVEST_ACTIVE": ("without_harvest_unavailable", "off_sem_safra"),
    "MANUAL_APPROVAL_ACTIVE": ("manual_ticket_not_waiting", "off_aprovacao"),
}


def item_desligado(nome):
    return f"desligado na nova: {nome} recusado com {PROVAS_DESLIGADO[nome][0]}, sem gravar"


ESQUEMAS_A_MAIS = "('payroll', 'printable_forms', 'tasks', 'fiscal', 'drying')"


class Estado(r5.R5):
    respostas_da_3 = r4.r3.Estado.respostas  # esconde locks.stock, que liga na nova

    def prepara(self):
        self.recusadas, self.sem_data, self.presos, self.lidos, self.ultimas = set(), set(), {}, [], []
        texto = git("grep", "-hE", r"const [A-Z0-9_]+_(ACTIVE|OPEN|OFFERED)", r1.NOVA, "--", "backend", "frontend")
        self.chaves = interruptores(texto.stdout)
        EstadoR1.prepara(self)
        for passo, _, _ in self.passos:
            self.planeja(self.item(f"{passo}: totais de dinheiro e estoque iguais antes e depois da troca"))
        for nome in (*ESPERAS, *NOVOS):
            self.planeja(self.item(nome))
        for nome in PROVAS_DESLIGADO:
            if self.chaves.get(nome) != "ligado":
                self.planeja(self.item(item_desligado(nome)))
        for nome, estado in sorted(self.chaves.items()):
            if nome in PROVAS_DESLIGADO and estado != "ligado":
                continue
            self.nota(f"interruptor {nome} na nova: {estado}: nenhuma prova escrita")
        self.escreve()

    # ---------- o codigo de cada recusa vai junto da falha ----------

    def pede(self, empresa, metodo, caminho, corpo=None):
        codigo, veio = super().pede(empresa, metodo, caminho, corpo)
        if not 200 <= codigo < 300:
            erro = veio.get("error", veio) if isinstance(veio, dict) else veio
            self.ultimas.append(f"{metodo} {caminho.split('?')[0]} {codigo} {json.dumps(erro, ensure_ascii=False)[:200]}")
        return codigo, veio

    def tenta(self, nomes, passo):
        self.ultimas = []
        return super().tenta(nomes, passo)

    def anota(self, nome, certo, detalhe=""):
        if not certo and self.ultimas:
            detalhe += " | respostas recusadas: " + " ; ".join(self.ultimas[-4:])
        super().anota(nome, certo, detalhe)

    # ---------- o que se compara ----------

    def respostas(self):
        respostas = self.respostas_da_3()
        for (_, caminho), dado in respostas.items():
            if caminho.startswith("/tickets/"):
                dado.pop("scale_redo_candidates", None)
        return respostas

    def sem_o_explicado(self, rota, corpo):
        if not isinstance(corpo, dict) or "data" not in corpo:
            return corpo
        if rota == "/permissions":
            return {**corpo, "data": [p for p in corpo["data"] if p not in SO_DA_NOVA]}
        if rota == "/tickets/{id}" and isinstance(corpo["data"], dict):
            return {**corpo, "data": {"scale_redo_candidates": [], **corpo["data"]}}
        return corpo

    def foto(self):
        foto = super().foto()
        for tabela, in self.sql(f"SELECT schemaname || '.' || tablename FROM pg_tables WHERE schemaname IN "
                                f"{ESQUEMAS_A_MAIS} AND tablename NOT IN ('_sqlx_migrations', 'inbox') ORDER BY 1"):
            chave = [c for c, in self.sql(
                "SELECT a.attname FROM pg_index i JOIN pg_attribute a ON a.attrelid = i.indrelid "
                f"AND a.attnum = ANY (i.indkey) WHERE i.indisprimary AND i.indrelid = '{tabela}'::regclass")]
            linhas = json.loads(self.sql(f"SELECT coalesce(jsonb_agg(to_jsonb(t)), '[]')::text FROM {tabela} t")[0][0])
            foto[tabela] = {json.dumps([linha[c] for c in chave] if chave else linha, sort_keys=True): linha
                            for linha in linhas}
        return foto

    def totais(self):
        titulos, baixas, comissoes, movimentos, retiradas, folhas = self.sql(
            "SELECT (SELECT count(*) FROM finance.titles), (SELECT count(*) FROM finance.settlements), "
            "(SELECT count(*) FROM finance.commissions), (SELECT count(*) FROM inventory.movements), "
            "(SELECT count(*) FROM finance.withdrawals), (SELECT concat_ws('/', count(*), sum(earnings), "
            "sum(deductions), sum(net)) FROM payroll.run_totals)")[0]
        return super().totais() + [titulos, baixas, comissoes, int(movimentos) - len(self.gravados), retiradas, folhas]

    # ---------- tempos ----------

    def sobe(self, arvore, rotulo):
        super().sobe(arvore, rotulo)
        self.saudavel_em = time.time()

    def troca(self, estado, passo, de, para):
        velha, comeco = self.conteiner("api"), time.time()
        antes = set(self.aplicadas())
        try:
            super().troca(estado, passo, de, para)
        finally:
            parou = self.evento(velha, "die", comeco)[0]
            if parou and getattr(self, "saudavel_em", 0) > comeco:
                self.nota(f"TEMPO fora do ar na troca \"{passo}\" (api antiga parou -> as três novas saudáveis): "
                          f"{self.saudavel_em - parou:.0f} s")
        self.tempos_das_migrations(passo, antes)

    def tempos_das_migrations(self, passo, antes):
        esquemas = [e for e, in self.sql("SELECT schemaname FROM pg_tables WHERE tablename = '_sqlx_migrations'")]
        linhas = self.sql(" UNION ALL ".join(
            f"SELECT '{e}', version, execution_time FROM {e}._sqlx_migrations" for e in esquemas))
        novas = [(int(ns) / 1e9, e, v) for e, v, ns in linhas if (e, int(v)) not in antes]
        if novas:
            pior = max(novas)
            self.nota(f"TEMPO das migrations na troca \"{passo}\": {len(novas)} aplicadas, soma "
                      f"{sum(n[0] for n in novas):.2f} s, a mais longa {pior[1]} {pior[2]} com {pior[0]:.2f} s")

    # ---------- pecas ----------

    def pede_ok(self, empresa, metodo, caminho, corpo=None, aceita=(200, 201)):
        codigo, veio = self.pede(empresa, metodo, caminho, corpo)
        if codigo not in aceita:
            raise Parada(f"{metodo} {caminho} respondeu {codigo}: {json.dumps(veio)[:300]}")
        return veio

    def confere(self, nome, erros, comparado):
        self.anota(nome, not erros, "; ".join(erros) or comparado)

    def conta_linhas(self, onde):
        return int(self.sql(f"SELECT count(*) FROM {onde}")[0][0])

    def produto(self):
        return self.produtos["wheat"]

    def movimento(self, tipo, quantidade, dono=None, safra=None, produto=None, **mais):
        linha = {"product_id": produto or self.produto(), "quantity": quantidade}
        linha.update({c: v for c, v in (("owner_id", dono), ("harvest_id", safra)) if v})
        return self.api("POST", "/movements", {"kind": tipo, "lines": [linha], **mais}, empresa=self.f)["id"]

    def manual(self, placa, bruto, **mais):
        ticket = self.api("POST", "/manual-tickets", {
            "direction": "inbound", "product_id": self.produto(), "own_stock": True, "gross_weight_kg": bruto,
            "tare_weight_kg": 15_000, "tractor_plate": placa, "reason": "paper_ticket",
            "second_weighing_at": (dt.datetime.now(dt.timezone.utc) - dt.timedelta(minutes=3)).isoformat(), **mais},
            empresa=self.f)["id"]
        return ticket

    def divida(self, produtor):
        linhas = self.api("GET", f"/grain-debts?owner_id={produtor}&per_page=100", empresa=self.f)
        return sum(d["open_quantity"] for d in linhas if d["product_id"] == self.produto())

    def retirada_de(self, movimento):
        return self.espera(120, "a retirada no financeiro", lambda: self.api(
            "GET", f"/withdrawals?movement_id={movimento}", empresa=self.f))[0]

    def permissoes_do_membro(self):
        return sorted(p for p, in self.sql(
            f"SELECT permission FROM party.member_permissions WHERE member_id = '{self.membro}'"))

    def como_membro(self, pedido):
        dono, self.sessao = self.sessao, self.sessao_membro
        try:
            return pedido()
        finally:
            self.sessao = dono

    def segunda_pessoa(self):
        dono, self.sessao = self.sessao, None
        try:
            contato = "segunda@ensaio.invalid"
            quem = str(uuid.UUID(self.api("POST", "/users", {
                "name": "Segunda Pessoa do Ensaio", "document": "111.444.777-35", "email": contato,
                "phone": "(14) 98888-8888", "confirmation_channel": "email"})["id"]))
            guardado = self.espera(60, "o código de entrada no banco", lambda: self.sql(
                f"SELECT code_hash FROM auth.login_codes WHERE user_id = '{quem}' ORDER BY created_at DESC LIMIT 1"))
            codigo = next((c for c in (f"{n:06d}" for n in range(1_000_000)) if hmac.new(
                self.chave_dos_codigos, c.encode(), hashlib.sha256).hexdigest() == guardado[0][0]), None)
            if codigo is None:
                raise Parada("nenhum código de 6 dígitos bate com o guardado")
            _, cabeca, _ = self.api("POST", "/auth/sessions", {"contact": contato, "code": codigo}, inteiro=True)
            self.sessao_membro = cabeca["Set-Cookie"].split(";")[0]
            self.segredos.append(self.sessao_membro.split("=", 1)[1])
            self.espera(60, "a segunda pessoa confirmada", lambda: self.sql(
                f"SELECT 1 FROM party.users WHERE id = '{quem}' AND confirmed_at IS NOT NULL"))
        finally:
            self.sessao = dono
        return contato

    # ---------- na antiga: o que fica esperando ----------

    def cria_dados(self):
        mes = super().cria_dados()
        self.monta_companhia()
        f = self.f
        self.movimento("adjustment", 100 * T, direction="increase", reason="Contagem inventada de trigo")
        self.cliente = self.pessoa_nova("Cliente Exemplo", "customer", f)
        self.produtor_antigo = self.pessoa_nova("Produtor Exemplo Antigo", "producer", f)
        e5, e6, e7, e8, e9 = ESPERAS[4:]
        self.tenta([ESPERAS[5]], self.prepara_milho)
        self.tenta([e5], self.prepara_desconhecido)
        self.tenta([e7], self.prepara_formulario)
        self.tenta([e8], self.prepara_conta)
        self.tenta([e9], self.prepara_membro)
        self.tenta([MEMBRO, TAREFA, V_TAREFA, I_TAREFA, CONVITE, V_CONVITE], self.prepara_fazenda)
        self.tenta([ACIMA], self.prepara_acima)
        self.sql("ALTER TABLE outbox.events ALTER COLUMN next_attempt_at SET DEFAULT now() + interval '1 day'")
        try:
            self.prende()
        finally:
            self.sql("ALTER TABLE outbox.events ALTER COLUMN next_attempt_at SET DEFAULT now()")
        return mes

    def prepara_milho(self):
        self.milho = self.balanca_manda("corn", "outbound", 25_100)
        self.espera_estoque(self.milho, "rejected")

    def prepara_desconhecido(self):
        self.desconhecido = self.balanca_manda("desconhecido", "inbound", 30_000)
        self.espera_estoque(self.desconhecido, "awaiting_links")

    def prepara_formulario(self):
        f = self.f
        self.modelo = self.api("POST", "/printable-forms/templates", {"kind": "document", "name": "Modelo inventado"},
                               empresa=f)["id"]
        rascunho = self.api("GET", f"/printable-forms/templates/{self.modelo}", empresa=f)["draft"]
        self.api("PUT", f"/printable-forms/templates/{self.modelo}/draft", {
            "definition": rascunho["definition"], "row_version": rascunho["row_version"]}, empresa=f)
        self.rascunho = self.le_rascunho()

    def le_rascunho(self):
        d = self.api("GET", f"/printable-forms/templates/{self.modelo}", empresa=self.f)["draft"]
        return d["definition"], d["row_version"]

    def prepara_conta(self):
        f = self.f
        caixa = self.api("POST", "/accounts", {"name": "Caixa inventado", "kind": "cash", "opening_balance": 1_000_000,
                                               "opening_on": self.hoje.isoformat()}, empresa=f)["id"]
        receita = self.api("POST", "/categories", {"name": "Receita inventada", "kind": "income"}, empresa=f)["id"]
        self.conta = self.api("POST", "/titles", {
            "kind": "receivable", "partner_id": self.cliente, "category_id": receita,
            "description": "Conta inventada", "installments": [{"amount": 100_000, "due_on": self.hoje.isoformat()}]},
            empresa=f)["id"]
        self.api("POST", "/settlements", {
            "title_id": self.conta, "version": self.api("GET", f"/titles/{self.conta}", empresa=f)["version"],
            "installment_number": 1, "account_id": caixa, "amount": 40_000, "settled_on": self.hoje.isoformat()},
            empresa=f)

    def prepara_membro(self):
        contato = self.segunda_pessoa()
        self.membro = self.api("POST", "/members", {
            "contact": contato, "role": "restricted",
            "permissions": ["partner:read", "title:read", "movement:create"]}, empresa=self.f)["id"]
        self.permissoes = self.permissoes_do_membro()

    def prepara_fazenda(self):
        self.fazenda = self.api("POST", "/companies", {"name": "Fazenda Exemplo", "kind": "farm",
                                                       "document": "12.345.678/0001-95"})["id"]

        def cria(caminho, corpo):
            return self.api("POST", caminho, corpo, empresa=self.fazenda)

        admitido = self.primeiro.isoformat()
        parceiro = self.pessoa_nova("Diarista Exemplo", "employee", self.fazenda)
        diarista = cria("/employees", {"partner_id": parceiro, "kind": "day_laborer", "job_title": "Diarista",
                                       "admitted_on": admitido})["id"]
        rubrica = cria("/payroll/rubrics", {
            "code": "1", "description": "Diária inventada", "nature": "earning", "management_category": "salary",
            "in_inss_base": True, "in_fgts_base": True, "in_irrf_base": True})["id"]
        cria("/payroll/runs", {
            "competence": admitido, "run_type": "monthly",
            "reported": {"earnings": 50_000, "deductions": 0, "net": 50_000},
            "employees": [{"employee_id": diarista, "job_title": "Diarista", "base_salary": 50_000,
                           "monthly_hours": 22_000, "inss_base": 50_000, "fgts_base": 50_000, "fgts_amount": 4_000,
                           "irrf_base": 50_000, "lines": [{"rubric_id": rubrica, "amount": 50_000}]}]})

    def pedido_acima(self):
        return {"producer_id": self.sem_grao, "product_id": self.produto(), "quantity": T, "price_per_sack": 12_000,
                "purchased_on": self.hoje.isoformat(), "spot_price": {}, "confirm_negative_balance": True}

    def saldo_do(self, produtor):
        return int(self.sql("SELECT coalesce(sum(quantity), 0) FROM inventory.stock_balances "
                            f"WHERE owner_id = '{produtor}'")[0][0])

    def prepara_acima(self):
        """A antiga aceita, com a confirmacao, a compra de quem nao tem grao nenhum."""
        self.sem_grao = self.pessoa_nova("Produtor Exemplo Sem Grão", "producer", self.f)
        self.api("POST", "/board-prices", {"product_id": self.produto(), "price_per_sack": 12_000}, empresa=self.f)
        self.acima = self.api("POST", "/purchases", self.pedido_acima(), empresa=self.f)["id"]
        self.espera(120, "a compra no estoque", lambda: self.api(
            "GET", f"/purchases/{self.acima}", empresa=self.f)["stock_movement_id"])
        self.acima_antes = (self.api("GET", f"/purchases/{self.acima}", empresa=self.f), self.saldo_do(self.sem_grao))

    def prova_acima(self):
        antes, saldo = self.acima_antes
        erros = [] if saldo == -T else [f"na antiga o saldo do produtor ficou {saldo}, e não {-T}"]
        erros += self.recusado("a mesma compra", "purchase_above_balance", lambda: self.pede(
            self.f, "POST", "/purchases", self.pedido_acima()))
        agora = self.api("GET", f"/purchases/{self.acima}", empresa=self.f)
        mudou = sorted(c for c in antes if antes[c] != agora.get(c))
        if mudou:
            erros.append(f"a compra antiga mudou em {', '.join(mudou)}")
        if self.saldo_do(self.sem_grao) != saldo:
            erros.append("o saldo do produtor mudou")
        self.confere(ACIMA, erros, "aceita na antiga; 422 purchase_above_balance na nova, nada gravado; "
                                   "a compra antiga e o saldo iguais")

    def segura(self, nome, objeto):
        """Os eventos presos que falam do objeto, fora os de auditoria."""
        ids = [i for i, in self.sql(
            "SELECT id FROM outbox.events WHERE next_attempt_at > now() + interval '12 hours' "
            f"AND event_type NOT LIKE '%ActionPerformed%' AND position('{objeto}' in payload::text) > 0")]
        if not ids:
            raise Parada(f"nenhum evento ficou preso: {nome}")
        self.presos[nome] = ids

    def prende(self):
        e1, e2, e3, e4, e6 = (*ESPERAS[:4], ESPERAS[5])

        def saida(nome, atributo, quantidade, **mais):
            def passo():
                feito = self.movimento("exit", quantidade, **mais)
                setattr(self, atributo, feito)
                self.segura(nome, feito)
            self.tenta([nome], passo)

        saida(e1, "saida", T, counterparty_id=self.cliente)
        saida(e2, "falhada", 2 * T, counterparty_id=self.cliente)
        saida(e3, "do_produtor", 30 * T, dono=self.produtor_antigo, confirm_negative_balance=True)
        if e2 not in self.recusadas:
            ids = ", ".join(f"'{i}'" for i in self.presos[e2])
            self.sql(f"UPDATE outbox.events SET attempts = 10, failed_at = now() WHERE id IN ({ids})")
        if e3 not in self.recusadas:
            novos = self.conta_linhas("outbox.events WHERE payload::text LIKE '%covered_quantity%'")
            if novos:
                self.anota(e3, False, "o evento da antiga já traz covered_quantity: não é o formato antigo")
                self.recusadas.add(e3)

        def manual():
            self.digitado = self.manual("UVW1X23", 41_000)
            self.segura(e4, self.digitado)

        def fechamento():
            self.fechados["corn"] = self.fecha("corn", surplus_price_per_sack=12_000)
            self.segura(e6, self.fechados["corn"])
            p = self.produto_do(f"/harvest-closings/{self.fechados['corn']}", "corn")
            if p["surplus_status"] != "requested":
                raise Parada(f"a sobra devia estar pedida: {p['surplus_status']}")

        self.tenta([e4], manual)
        if e6 not in self.recusadas:
            self.tenta([e6], fechamento)

    # ---------- na nova ----------

    def processado(self, nome):
        """Cada evento preso saiu da fila e tem linha em inbox. Devolve quem o tratou."""
        ids = ", ".join(f"'{i}'" for i in self.presos[nome])
        self.espera(180, "o evento preso sair da fila", lambda: not self.conta_linhas(
            f"outbox.events WHERE id IN ({ids})"))
        inboxes = [e for e, in self.sql("SELECT schemaname FROM pg_tables WHERE tablename = 'inbox'")]
        quem = sorted(s for s, in self.sql(" UNION ALL ".join(
            f"SELECT '{e}/' || subscriber FROM {e}.inbox WHERE event_id IN ({ids})" for e in inboxes)))
        if not quem:
            raise Parada("o evento saiu da fila e nenhum assinante o marcou em inbox")
        return ", ".join(quem)

    def um_efeito(self, onde):
        self.espera(120, "o efeito do evento", lambda: self.conta_linhas(onde))
        time.sleep(6)
        return self.conta_linhas(onde)

    def efeitos(self):
        """O efeito unico de cada espera, para contar de novo na ida de novo."""
        onde = {
            0: lambda: f"finance.sales WHERE movement_id = '{self.saida}'",
            1: lambda: f"finance.sales WHERE movement_id = '{self.falhada}'",
            2: lambda: f"finance.withdrawals WHERE movement_id = '{self.do_produtor}'",
            3: lambda: f"inventory.movements WHERE origin = 'ticket' AND origin_id = '{self.digitado}'",
            4: lambda: f"inventory.movements WHERE origin = 'ticket' AND origin_id = '{self.desconhecido}'",
            5: lambda: f"inventory.movements WHERE origin = 'harvest_closing' AND company_id = '{self.f}' "
                       f"AND id IN (SELECT movement_id FROM inventory.movement_lines WHERE product_id = "
                       f"'{self.produtos['corn']}')",
        }
        return {n: texto for n, texto in onde.items() if ESPERAS[n] not in self.recusadas}

    def prova_espera(self, n):
        erros, comparado = [], ""
        nome = ESPERAS[n]
        if n == 1:
            if self.conta_linhas(f"{self.efeitos()[1]()}") or not self.conta_linhas(
                    f"outbox.events WHERE id = '{self.presos[nome][0]}' AND failed_at IS NOT NULL"):
                erros.append("depois da troca o evento devia seguir falhado, sem venda")
            for evento in self.presos[nome]:
                self.docker("exec", self.conteiner("api"), "/usr/local/bin/app", "requeue-failed", "--id", evento)
        if n == 4:
            if self.ticket(self.desconhecido)["stock_status"] != "awaiting_links" or self.conta_linhas(
                    self.efeitos()[4]()):
                erros.append("depois da troca o ticket devia seguir aguardando, sem movimento")
            apelido = self.sql(f"SELECT id FROM weighing.product_aliases WHERE company_id = '{self.f}' "
                               "AND external_id = 'desconhecido'")[0][0]
            self.api("PATCH", f"/product-aliases/{apelido}", {"product_id": self.produto()}, empresa=self.f)
            self.espera_estoque(self.desconhecido, "posted")
        else:
            comparado = f"assinantes: {self.processado(nome)}; "
        if (quantos := self.um_efeito(self.efeitos()[n]())) != 1:
            erros.append(f"{quantos} efeitos, e não 1")
        if n == 2:
            r = self.retirada_de(self.do_produtor)
            if (r["quantity"], r["charged_quantity"], r["uncovered_quantity"]) != (30 * T, 30 * T, 0):
                erros.append(f"(quantidade, cobrada, descoberta): {r['quantity']}, {r['charged_quantity']}, "
                             f"{r['uncovered_quantity']}")
        if n == 5:
            p = self.produto_do(f"/harvest-closings/{self.fechados['corn']}", "corn")
            self.espera_estoque(self.milho, "posted")
            if p["surplus_status"] != "recorded":
                erros.append(f"sobra {p['surplus_status']}")
        self.confere(nome, erros, comparado + "um efeito")

    def prova_rascunho(self):
        self.confere(ESPERAS[6], [] if self.le_rascunho() == self.rascunho else ["a definição ou a row_version mudou"],
                     "definição e row_version iguais")

    def prova_aberto(self):
        aberto = self.api("GET", f"/titles/{self.conta}", empresa=self.f)["open_amount"]
        self.confere(ESPERAS[7], [] if aberto == 60_000 else [f"em aberto {aberto}"], "em aberto 60000 centavos")

    def prova_membro(self):
        erros = []
        if (veio := self.permissoes_do_membro()) != self.permissoes:
            erros.append(f"permissões {self.permissoes} -> {veio}")
        codigos = self.como_membro(lambda: (
            self.pede(self.f, "GET", "/titles")[0], self.pede(self.f, "GET", "/accounts")[0],
            self.pede(self.f, "POST", "/movements", {"kind": "entry", "lines": [
                {"product_id": self.produto(), "quantity": 1_000}]})[0]))
        if codigos[0] != 200 or codigos[1] != 403 or codigos[2] not in (200, 201):
            erros.append(f"(contas, caixas, movimento) responderam {codigos}")
        self.confere(ESPERAS[8], erros, f"permissões guardadas iguais; respostas {codigos}")

    def grava_na_nova(self):
        self.sql("UPDATE outbox.events SET next_attempt_at = now() WHERE failed_at IS NULL")
        for n in range(6):
            if ESPERAS[n] not in self.recusadas:
                self.tenta([ESPERAS[n]], lambda: self.prova_espera(n))
        for n, prova in ((6, self.prova_rascunho), (7, self.prova_aberto), (8, self.prova_membro)):
            if ESPERAS[n] not in self.recusadas:
                self.tenta([ESPERAS[n]], prova)
        self.tenta([RETIRADA, V_TAXA, V_PERDAO, I_PERDAO], self.grava_retirada)
        self.tenta([DESCONTOS, V_TICKET], self.grava_descontos)
        if MEMBRO not in self.recusadas:
            self.tenta([MEMBRO, V_MEMBRO], self.grava_membro)
        self.tenta([SOJA, FECHADA], self.grava_soja)
        if FECHADA not in self.recusadas:
            self.tenta([FECHADA], self.prova_fechada)
        for nome, (_, metodo) in PROVAS_DESLIGADO.items():
            estado = self.chaves.get(nome)
            if estado == "ligado":
                continue
            item = item_desligado(nome)
            if estado != "desligado":
                self.anota(item, False, "não achei o interruptor na nova")
                continue
            self.tenta([item], getattr(self, metodo))
        if TAREFA not in self.recusadas:
            self.tenta([TAREFA, V_TAREFA, I_TAREFA], self.grava_tarefa)
        if ACIMA not in self.recusadas:
            self.tenta([ACIMA], self.prova_acima)
        self.tenta([INDICES], self.prova_indices)
        self.tenta([DESFEITA], self.grava_desfeita)
        self.tenta([UMIDADE], self.grava_umidade)
        if CONVITE not in self.recusadas:
            self.tenta([CONVITE, V_CONVITE], self.grava_convite)
        # Por ultimo: com um imposto ativo, toda compra passa a pedir a nota do produtor.
        self.tenta([IMPOSTO], self.grava_imposto)
        self.tenta([V_ABREM], self.guarda_lidos)

    def grava_retirada(self):
        self.produtor = self.pessoa_nova("Produtor Exemplo Novo", "producer", self.f)
        self.movimento("entry", 24 * T, dono=self.produtor)
        saida = self.movimento("exit", 30 * T, dono=self.produtor, confirm_negative_balance=True)
        r, erros = self.retirada_de(saida), []
        self.retirada = r["id"]
        if r["uncovered_quantity"] != 6 * T:
            erros.append(f"descoberta {r['uncovered_quantity']}")
        erros += self.confere_taxa(200)
        abertas = [self.divida(self.produtor)]
        primeiro = self.perdoa(T)
        abertas.append(self.divida(self.produtor))
        self.pede_ok(self.f, "POST", f"/grain-debts/waivers/{primeiro['action_id']}/reverse", {"reason": MOTIVO})
        abertas.append(self.divida(self.produtor))
        self.perdao = self.perdoa(2 * T)
        abertas.append(self.divida(self.produtor))
        if abertas != [6 * T, 5 * T, 6 * T, 4 * T]:
            erros.append(f"dívida aberta a cada passo: {abertas}")
        self.confere(RETIRADA, erros, "6 t descobertas; R$ 2,00 por saca sobre 24 t; dívida 6 -> 5 -> 6 -> 4 t")

    def perdoa(self, quantidade):
        caminho = f"/grain-debts/history?owner_id={self.produtor}&per_page=100"
        antes = {h["movement_id"] for h in self.api("GET", caminho, empresa=self.f)}
        self.pede_ok(self.f, "POST", "/grain-debts/waive", {
            "owner_id": self.produtor, "product_id": self.produto(), "harvest_id": None, "quantity": quantidade,
            "reason": MOTIVO, "expected_open_quantity": self.divida(self.produtor)})
        novos = [h for h in self.api("GET", caminho, empresa=self.f) if h["movement_id"] not in antes]
        if len(novos) != 1:
            raise Parada(f"o Não cobrar gravou {len(novos)} linhas no histórico")
        return novos[0]

    def confere_taxa(self, por_saca):
        self.pede_ok(self.f, "PATCH", f"/withdrawals/{self.retirada}", {"fee_per_sack": por_saca})
        r = self.api("GET", f"/withdrawals/{self.retirada}", empresa=self.f)
        veio = (r["charged_quantity"], (r["charge"] or {}).get("value"))
        certo = (24 * T, 24 * T // SACA * por_saca)
        return [] if veio == certo else [f"(cobrada, valor) {veio}, e não {certo}"]

    def grava_descontos(self):
        self.com_desconto = self.manual("XYZ1A23", 45_000, manual_discounts={"moisture": "2.00"})
        self.espera(120, "o ticket com desconto no estoque",
                    lambda: self.ticket_lancado(self.f, self.com_desconto))
        t = self.ticket(self.com_desconto)
        self.confere(DESCONTOS, [] if t["discounts"] else ["o ticket ficou sem desconto"],
                     f"{len(t['discounts'])} desconto(s); peso final {t['final_weight_kg']} kg")

    def grava_membro(self):
        self.pede_ok(self.f, "PATCH", f"/members/{self.membro}",
                     {"permissions": [*self.permissoes, GERENCIA, VINCULADO]})
        erros = [f"{p} não foi gravada" for p in (GERENCIA, VINCULADO) if p not in self.permissoes_do_membro()]

        def cria(caminho, corpo):
            return self.api("POST", caminho, corpo, empresa=self.fazenda)

        setor = cria("/payroll/cost-centers", {"kind": "silo", "name": "Setor inventado"})["id"]
        parceiro = self.pessoa_nova("Diarista Exemplo Dois", "employee", self.fazenda)
        diarista = cria("/employees", {"partner_id": parceiro, "kind": "day_laborer", "job_title": "Diarista",
                                       "admitted_on": self.primeiro.isoformat(), "cost_center_id": setor})["id"]
        veio = self.api("GET", f"/employees/{diarista}", empresa=self.fazenda)["cost_center_id"]
        if veio != setor:
            erros.append("o diarista ficou sem o setor")
        self.diarista = diarista
        self.confere(MEMBRO, erros, "permissão gravada; diarista aceita setor")

    def grava_soja(self):
        self.soja = self.balanca_manda("soybean", "outbound", 25_100)
        self.espera_estoque(self.soja, "rejected")
        falta = self.previa_da_soja()[1]
        produto, caminho = self.produtos["soybean"], "/harvest-closings"

        def corpo(**mais):
            return {"harvest_id": self.safras["soybean"],
                    "products": [{"product_id": produto, "beyond_stock_quantity": falta, **mais}]}

        erros = [] if falta == 100_000 else [f"falta na prévia {falta}"]
        erros += self.recusado("sem escolha", '"field": "products.0.beyond_stock"',
                               lambda: self.pede(self.f, "POST", caminho, corpo()))
        primeiro = self.api("POST", caminho, corpo(beyond_stock="missing_entry"), empresa=self.f)["id"]
        p = self.produto_do(f"{caminho}/{primeiro}", "soybean")
        if (p["missing_quantity"], p["surplus_quantity"]) != (falta, 0):
            erros.append(f"com falta de entrada: (falta, sobra) {(p['missing_quantity'], p['surplus_quantity'])}")
        self.pede_ok(self.f, "POST", f"{caminho}/{primeiro}/reopen", {"reason": MOTIVO})
        self.fechados["soybean"] = self.api("POST", caminho, corpo(
            beyond_stock="technical_surplus", surplus_price_per_sack=12_000), empresa=self.f)["id"]
        self.espera(180, "a sobra da soja no estoque", lambda: self.produto_do(
            f"{caminho}/{self.fechados['soybean']}", "soybean")["surplus_status"] == "recorded")
        self.espera_estoque(self.soja, "posted")
        self.confere(SOJA, erros, "falta de 100 kg; sem escolha recusado; sobra técnica gravada e carga lançada")

    def prova_fechada(self):
        safra, soja = self.safras["soybean"], self.produtos["soybean"]
        produtor = self.pessoa_nova("Produtor Exemplo da Soja", "producer", self.f)
        self.api("POST", "/board-prices", {"product_id": soja, "price_per_sack": 12_000}, empresa=self.f)
        erros = self.recusado("compra", "harvest_closing_in_force", lambda: self.pede(self.f, "POST", "/purchases", {
            "producer_id": produtor, "product_id": soja, "harvest_id": safra, "quantity": T,
            "purchased_on": self.hoje.isoformat(), "price_per_sack": 12_000, "spot_price": {},
            "confirm_negative_balance": True}))
        erros += self.recusado("retirada", "harvest_closing_in_force", lambda: self.pede(self.f, "POST", "/movements", {
            "kind": "exit", "confirm_negative_balance": True,
            "lines": [{"product_id": soja, "harvest_id": safra, "owner_id": produtor, "quantity": T}]}))
        self.confere(FECHADA, erros, "as duas com harvest_closing_in_force, totais e contagens iguais")

    # ---------- desligados ----------

    def desligado(self, nome, pedido):
        codigo_esperado = PROVAS_DESLIGADO[nome][0]
        antes = self.foto_quieta()
        codigo, corpo = pedido()
        time.sleep(3)
        depois = self.foto()
        mudou = sorted(t for t in {*antes, *depois} if antes.get(t) != depois.get(t))
        erros = []
        if not (400 <= codigo < 500 and codigo_esperado in json.dumps(corpo)):
            erros.append(f"respondeu {codigo} {json.dumps(corpo)[:180]}")
        if mudou:
            erros.append(f"gravou em {', '.join(mudou)}")
        self.confere(item_desligado(nome), erros, f"{codigo} {codigo_esperado}; {len(antes)} tabelas iguais")

    def off_adiantamento(self):
        e = self.empresas[0]
        caixa = self.conta_de(e, "Caixa Ensaio")
        self.desligado("CONTRACT_ADVANCE_ACTIVE", lambda: self.pede(
            e, "POST", f"/contracts/{self.alvos[e]['compra_c']}/advances",
            {"account_id": caixa, "amount": 1_000, "paid_on": self.hoje.isoformat()}))

    def off_credito(self):
        e = self.empresas[0]
        conta = self.api("POST", "/titles", {
            "kind": "receivable", "partner_id": self.alvos[e]["comprador"], "category_id": self.alvos[e]["receita"],
            "description": "Conta inventada do crédito", "confirm_duplicate": True,
            "installments": [{"amount": 5_000, "due_on": self.hoje.isoformat()}]}, empresa=e)["id"]
        baixa = self.api("POST", "/settlements", {
            "title_id": conta, "version": self.api("GET", f"/titles/{conta}", empresa=e)["version"],
            "installment_number": 1, "account_id": self.conta_de(e, "Caixa Ensaio"), "amount": 1_000,
            "settled_on": self.hoje.isoformat()}, empresa=e)["id"]
        self.desligado("CUSTOMER_CREDIT_ACTIVE", lambda: self.pede(
            e, "DELETE", f"/settlements/{baixa}", {"reason": MOTIVO, "to_correct": False, "keep_as_credit": True}))

    def ticket_simples(self, placa, bruto):
        ticket = self.manual(placa, bruto)
        self.espera(120, "o ticket no estoque", lambda: self.ticket_lancado(self.f, ticket))
        return ticket

    def off_sem_safra(self):
        ticket = self.ticket_simples("BCD1E23", 43_000)
        self.desligado("WITHOUT_HARVEST_ACTIVE", lambda: self.pede(
            self.f, "POST", "/tickets/without-harvest", {"ticket_ids": [ticket], "without_harvest": True}))

    def off_aprovacao(self):
        ticket = self.ticket_simples("CDE1F23", 44_000)
        versao = int(self.sql(f"SELECT version FROM weighing.tickets WHERE id = '{ticket}'")[0][0])
        self.desligado("MANUAL_APPROVAL_ACTIVE", lambda: self.pede(
            self.f, "POST", f"/manual-tickets/{ticket}/approve", {"version": versao}))

    def off_estorno_cobranca(self):
        produtor = self.pessoa_nova("Produtor Exemplo da Cobrança", "producer", self.f)
        self.movimento("exit", 2 * T, dono=produtor, confirm_negative_balance=True)
        caminho = f"/grain-debts/history?owner_id={produtor}&action=charged&per_page=100"
        self.pede_ok(self.f, "POST", "/grain-debts/charge", {
            "owner_id": produtor, "product_id": self.produto(), "harvest_id": None, "quantity": T,
            "price_per_sack": 10_000, "expected_open_quantity": self.divida(produtor), "confirmed": True})
        cobranca = self.api("GET", caminho, empresa=self.f)[0]["movement_id"]
        self.espera(120, "a venda da cobrança", lambda: self.conta_linhas(
            f"finance.sales WHERE movement_id = '{cobranca}'"))
        self.desligado("GRAIN_DEBT_CHARGE_REVERSAL_ACTIVE", lambda: self.pede(
            self.f, "POST", f"/movements/{cobranca}/reverse", {}))

    # ---------- tarefa ----------

    def grava_tarefa(self):
        corpo = {"title": "Tarefa só com título", "responsible_ids": [self.pessoa]}
        codigo, veio = self.pede(self.fazenda, "POST", "/tasks", corpo)
        if codigo in (200, 201):
            self.tarefa, como = veio["data"]["id"], "criada sem área pela API"
        else:
            area = self.api("POST", "/areas", {"name": "Área inventada"}, empresa=self.fazenda)["id"]
            self.tarefa = self.api("POST", "/tasks", {**corpo, "area_id": area}, empresa=self.fazenda)["id"]
            limpa = self.pede(self.fazenda, "PATCH", f"/tasks/{self.tarefa}", {"area_id": None})[0]
            if limpa == 200:
                como = f"POST sem área respondeu {codigo}; área tirada pela API (PATCH)"
            else:
                self.sql(f"UPDATE tasks.tasks SET area_id = NULL, sector_id = NULL WHERE id = '{self.tarefa}'")
                como = f"POST sem área respondeu {codigo} e PATCH {limpa}; área tirada por SQL"
        area = self.api("GET", f"/tasks/{self.tarefa}", empresa=self.fazenda)["area"]
        self.confere(TAREFA, [] if area is None else ["a tarefa ficou com área"], como)

    # ---------- o que entrou depois ----------

    def prova_indices(self):
        nomes = CONCORRENTE.findall(sql_novo(r1.ANTIGA, r1.NOVA))
        lista = ", ".join(f"'{n}'" for n in nomes) or "''"
        valem = {n for n, vale in self.sql("SELECT c.relname, i.indisvalid FROM pg_index i JOIN pg_class c "
                                           f"ON c.oid = i.indexrelid WHERE c.relname IN ({lista})") if vale == "t"}
        faltam = sorted(set(nomes) - valem)
        self.confere(INDICES, [f"faltam ou não valem: {faltam}"] if faltam or not nomes else [],
                     f"{', '.join(nomes)} valem")

    def grava_umidade(self):
        self.carga += 1
        agora = dt.datetime.now(dt.timezone.utc)
        ticket = self.api("POST", "/tickets", {
            "scale_id": self.balanca, "external_id": f"r7-u{self.carga}", "scale_code": f"{7000 + self.carga}",
            "direction": "inbound", "tare_weight_kg": 15_000, "gross_weight_kg": 45_000,
            "first_weighing_at": (agora - dt.timedelta(minutes=30)).isoformat(),
            "second_weighing_at": (agora - dt.timedelta(minutes=5)).isoformat(), "tractor_plate": "RST9U99",
            "product": {"external_id": "wheat", "name": "wheat"},
            "participants": [{"partner_type": "producer", "external_id": "casa", "name": "Estoque próprio"}],
            "discounts": [{"external_id": c, "name": f"Desconto {c}", "measured_value": "16.0", "weight_kg": "100"}
                          for c in ("A", "B")]}, empresa=self.f)["id"]
        self.espera_estoque(ticket, "posted")
        nomes = {a["external_id"]: a["id"] for a in self.api("GET", "/discount-aliases?per_page=100", empresa=self.f)}
        erros, vistos = [], []
        for codigo in ("A", "B"):
            caminho = f"/discount-aliases/{nomes[codigo]}"
            n = self.api("GET", f"{caminho}/received-tickets?moisture=true", empresa=self.f)
            vistos.append((n["tickets"], n["with_two_moistures"]))
            certo = {"moisture": True, "received_tickets": n["tickets"],
                     "received_with_two_moistures": n["with_two_moistures"]}
            if codigo == "B":
                erros += self.recusado("segundo número errado", "received_tickets_changed", lambda: self.pede(
                    self.f, "PATCH", caminho, {**certo, "received_with_two_moistures": 0}))
            if not self.pede_ok(self.f, "PATCH", caminho, certo)["data"]["moisture"]:
                erros.append(f"{codigo} não ficou marcado")
        if vistos != [(1, 0), (1, 1)]:
            erros.append(f"(tickets, com duas umidades) de A e de B: {vistos}")
        self.confere(UMIDADE, erros, f"A e B mostraram {vistos}; número errado 409; certo grava")

    def compra(self, produtor, **mais):
        compra = self.api("POST", "/purchases", {
            "producer_id": produtor, "product_id": self.produto(), "quantity": T, "price_per_sack": 12_000,
            "purchased_on": self.hoje.isoformat(), "spot_price": {}, **mais}, empresa=self.f)["id"]
        movimento = self.espera(120, "a compra no estoque", lambda: self.api(
            "GET", f"/purchases/{compra}", empresa=self.f)["stock_movement_id"])
        return compra, movimento

    def grava_desfeita(self):
        dias = dt.timedelta(days=60)
        safra = self.api("POST", "/harvests", {
            "name": "Trigo a fechar", "crop": "wheat", "starts_on": (self.hoje - dias).isoformat(),
            "ends_on": (self.hoje + dias).isoformat()}, empresa=self.f)["id"]
        produtor = self.pessoa_nova("Produtor Exemplo do Trigo", "producer", self.f)
        self.api("POST", "/board-prices", {"product_id": self.produto(), "price_per_sack": 12_000}, empresa=self.f)
        self.movimento("entry", 2 * T, dono=produtor, safra=safra)
        _, movimento = self.compra(produtor, harvest_id=safra)
        self.fechados["wheat"] = self.api("POST", "/harvest-closings", {
            "harvest_id": safra, "products": [{"product_id": self.produto()}]}, empresa=self.f)["id"]
        erros = self.recusado("desfazer", "harvest_closing_in_force", lambda: self.pede(
            self.f, "POST", f"/movements/{movimento}/reverse", {}))
        self.confere(DESFEITA, erros, "422 harvest_closing_in_force, totais e contagens iguais")

    def retidos(self):
        """A lista de impostos retidos, que exige o período."""
        folga = dt.timedelta(days=40)
        return (f"/purchase-withholdings?from={(self.hoje - folga).isoformat()}"
                f"&to={(self.hoje + folga).isoformat()}")

    def grava_imposto(self):
        """A compra fica marcada como as antigas que esperam o recalculo, por SQL; a tela simula e aplica."""
        recebe = self.pessoa_nova("Fisco Exemplo", "customer", self.f)
        self.api("POST", "/withholding-taxes", {
            "name": "Retenção inventada", "rate": "1.5", "payee_id": recebe, "due_day": 20, "active": True,
            "withheld_by_default": True}, empresa=self.f)
        produtor = self.pessoa_nova("Produtor Exemplo do Imposto", "producer", self.f)
        self.movimento("entry", 2 * T, dono=produtor)
        compra, _ = self.compra(produtor, producer_note="note_to_come")
        caminho = f"{self.retidos()}&producer_id={produtor}"

        def retido():
            return [(w["competence"], w["amount"], w["competence_pending"])
                    for w in self.api("GET", caminho, empresa=self.f)]

        certo = self.espera(120, "o imposto retido da compra", retido)
        self.sql("UPDATE finance.purchases SET competence_pending = competence, "
                 f"competence_pending_reason = 'awaiting_recompute' WHERE id = '{compra}'")
        antes, pedido = self.totais(), {"purchase_ids": [compra]}

        def recalcula(**mais):
            return self.api("POST", "/purchase-withholdings/recompute-competence", {**pedido, **mais},
                            empresa=self.f, aceita=(200,))

        simulado = recalcula(mode="dry_run")
        recalcula(mode="apply", plan_digest=simulado["plan_digest"])
        resta = recalcula(mode="dry_run")["summary"]["pending_cleared"]
        numeros = (simulado["summary"]["pending_cleared"], resta)
        erros = [] if numeros == (1, 0) else [f"(a corrigir antes, depois) {numeros}"]
        if retido() != certo:
            erros.append(f"(mês, valor, pendente) {certo} -> {retido()}")
        if self.totais() != antes:
            erros.append("os totais mudaram")
        self.confere(IMPOSTO, erros, "simulação 1, aplicado, depois 0; mês, valor e totais iguais")

    def grava_convite(self):
        parceiro = self.pessoa_nova("Diarista Exemplo Convidado", "employee", self.fazenda)
        self.convidado = self.api("POST", "/employees", {
            "partner_id": parceiro, "kind": "day_laborer", "job_title": "Diarista",
            "admitted_on": self.primeiro.isoformat()}, empresa=self.fazenda)["id"]
        caminho = f"/employees/{self.convidado}/time-clock"
        self.pede_ok(self.fazenda, "POST", f"{caminho}/invitation", {"phone": "(14) 97777-7777"})
        estado = self.api("GET", caminho, empresa=self.fazenda)["state"]
        linhas = self.conta_linhas(f"staff.time_clock_invitations WHERE employee_id = '{self.convidado}'")
        self.confere(CONVITE, [] if (estado, linhas) == ("invited", 1) else [f"estado {estado}, linhas {linhas}"],
                     "estado invited, uma linha")

    # ---------- o que se abre na nova e na volta ----------

    def caminhos_novos(self):
        f = self.f
        caminhos = [(f, c) for c in ("/tickets", "/harvest-closings", "/withdrawals", "/grain-debts",
                                     "/grain-debts/history", "/movements", "/sales", "/titles", "/members",
                                     "/purchases", self.retidos(), "/discount-aliases")]
        caminhos += [(f, f"/{rota}/{getattr(self, atributo)}") for rota, atributo in (
            ("tickets", "com_desconto"), ("tickets", "digitado"), ("tickets", "desconhecido"), ("titles", "conta"),
            ("members", "membro"), ("printable-forms/templates", "modelo"), ("withdrawals", "retirada"),
            ("purchases", "acima"))
            if hasattr(self, atributo)]
        caminhos += [(f, f"/harvest-closings/{i}") for i in self.fechados.values()]
        if hasattr(self, "fazenda"):
            caminhos += [(self.fazenda, c) for c in ("/employees", "/payroll/runs", "/tasks")]
            caminhos += [(self.fazenda, f"/{rota}/{getattr(self, atributo)}") for rota, atributo in (
                ("tasks", "tarefa"), ("employees", "diarista")) if hasattr(self, atributo)]
        return caminhos

    def guarda_lidos(self):
        caminhos = self.caminhos_novos()
        fechados = [c.split("?")[0] for e, c in caminhos if self.pede(e, "GET", c)[0] != 200]
        if fechados:
            raise Parada(f"não abriram já na nova: {', '.join(fechados[:8])}")
        self.lidos = caminhos

    # ---------- a volta ----------

    def confere_volta(self):
        for nome, prova in ((V_ABREM, self.volta_abrem), (V_TAXA, self.volta_taxa), (V_PERDAO, self.volta_perdao),
                            (V_TICKET, self.volta_ticket), (V_MEMBRO, self.volta_membro),
                            (V_TAREFA, self.volta_tarefa), (V_MILHO, self.volta_milho), (V_CONTA, self.volta_conta),
                            (V_CONVITE, self.volta_convite)):
            if nome not in self.recusadas:
                self.tenta([nome], prova)

    def volta_abrem(self):
        erros = []
        for empresa, caminho in self.lidos:
            codigo = self.pede(empresa, "GET", caminho)[0]
            if codigo != 200:
                erros.append(f"{caminho.split('?')[0]}: {codigo}")
        self.confere(V_ABREM, erros[:8], f"{len(self.lidos)} endereços responderam 200")

    def volta_taxa(self):
        self.confere(V_TAXA, self.confere_taxa(250), "R$ 2,50 por saca sobre 24 t; as 6 t descobertas sem taxa")

    def volta_perdao(self):
        erros = []
        codigo = self.pede(self.f, "POST", "/grain-debts/waive", {
            "owner_id": self.produtor, "product_id": self.produto(), "harvest_id": None, "quantity": T,
            "reason": MOTIVO, "expected_open_quantity": self.divida(self.produtor)})[0]
        if codigo != 404:
            erros.append(f"/grain-debts/waive respondeu {codigo}")
        erros += self.recusado("estornar o movimento do Não cobrar", "movement_not_reversible", lambda: self.pede(
            self.f, "POST", f"/movements/{self.perdao['movement_id']}/reverse", {}))
        self.confere(V_PERDAO, erros, "404; movement_not_reversible, nada gravado")

    def volta_ticket(self):
        t = self.ticket(self.com_desconto)
        caminho = f"/tickets/{self.com_desconto}"
        erros = self.recusado("peso novo", '"field": "gross_weight_kg"', lambda: self.pede(
            self.f, "PATCH", caminho, {"gross_weight_kg": t["gross_weight_kg"] + 100, "reason": MOTIVO}))
        codigo = self.pede(self.f, "PATCH", caminho, {"tractor_plate": "EFG1H23", "reason": MOTIVO})[0]
        if codigo != 200:
            erros.append(f"a placa respondeu {codigo}")
        codigo = self.pede(self.f, "PATCH", caminho, {"manual_discounts": {"moisture": "1.00"}, "reason": MOTIVO})[0]
        if codigo != 400:
            erros.append(f"manual_discounts respondeu {codigo}")
        if self.ticket(self.com_desconto)["discounts"] != t["discounts"]:
            erros.append("os descontos mudaram")
        self.confere(V_TICKET, erros, "422 em gross_weight_kg; placa 200; manual_discounts 400; descontos iguais")

    def volta_membro(self):
        visto = self.api("GET", f"/members/{self.membro}", empresa=self.f)["permissions"]
        self.pede_ok(self.f, "PATCH", f"/members/{self.membro}",
                     {"permissions": [*(p for p in visto if p != GERENCIA), "partner:create"]})
        veio = self.permissoes_do_membro()
        erros = [p for p in (GERENCIA, VINCULADO, "partner:create") if p not in veio]
        self.confere(V_MEMBRO, [f"sem {', '.join(erros)}"] if erros else [],
                     f"edição sem a permissão nova na lista; guardadas: {veio}")

    def volta_tarefa(self):
        self.titulo_da_volta = "Tarefa editada na volta"
        self.pede_ok(self.fazenda, "PATCH", f"/tasks/{self.tarefa}", {"title": self.titulo_da_volta})
        codigos = [self.pede(self.fazenda, "GET", c)[0] for c in (
            "/tasks", f"/tasks/{self.tarefa}", f"/tasks/summary?month={self.hoje.strftime('%Y-%m')}")]
        area = self.api("GET", f"/tasks/{self.tarefa}", empresa=self.fazenda)["area"]
        erros = [] if codigos == [200] * 3 and area is None else [f"(lista, página, resumo) {codigos}; área {area}"]
        self.confere(V_TAREFA, erros, "editada sem área; lista, página e resumo 200")

    def volta_milho(self):
        antes = self.totais()
        erros = self.recusado("prévia", "harvest_already_closed", lambda: self.pede(
            self.f, "GET", f"/harvest-closings/preview?harvest_id={self.safras['corn']}"))
        codigo = self.pede(self.f, "GET", f"/harvest-closings/{self.fechados['corn']}")[0]
        if codigo != 200:
            erros.append(f"o fechamento respondeu {codigo}")
        if self.totais() != antes:
            erros.append("os totais mudaram")
        self.confere(V_MILHO, erros, "422 harvest_already_closed, como nas três versões; fechamento 200; nada gravado")

    def volta_conta(self):
        self.pede_ok(self.f, "POST", f"/partners/{self.cliente}/payment-accounts", {"method": "cash"})
        self.confere(V_CONTA, [], "cadastro aceito")

    def volta_convite(self):
        codigo = self.pede(self.fazenda, "DELETE", f"/employees/{self.convidado}")[0]
        fica = self.conta_linhas(f"staff.time_clock_invitations WHERE employee_id = '{self.convidado}'")
        self.confere(V_CONVITE, [] if codigo in (200, 204) else [f"excluir respondeu {codigo}"],
                     f"excluir {codigo}; convites que sobram dele: {fica}")

    # ---------- ida de novo ----------

    def prova_recusa(self):
        for nome, prova in ((I_ESPERA, self.ida_espera), (I_PERDAO, self.ida_perdao), (I_TAREFA, self.ida_tarefa),
                            (I_CONTA, self.ida_conta)):
            if nome not in self.recusadas and (nome != I_CONTA or V_CONTA not in self.recusadas):
                self.tenta([nome], prova)
        EstadoR1.prova_recusa(self)

    def ida_espera(self):
        contados = {n + 1: self.conta_linhas(onde()) for n, onde in self.efeitos().items()}
        erros = [f"espera {n}: {q}" for n, q in contados.items() if q != 1]
        if len(contados) != 6:
            erros.append(f"só {len(contados)} das 6 esperas com efeito chegaram aqui")
        self.confere(I_ESPERA, erros, f"um efeito em cada uma: {contados}")

    def ida_perdao(self):
        antes = self.divida(self.produtor)
        self.pede_ok(self.f, "POST", f"/grain-debts/waivers/{self.perdao['action_id']}/reverse", {"reason": MOTIVO})
        depois = self.divida(self.produtor)
        self.confere(I_PERDAO, [] if depois - antes == 2 * T else [f"dívida {antes} -> {depois}"],
                     f"dívida {antes} -> {depois} g")

    def ida_tarefa(self):
        linhas = self.api("GET", "/tasks?without_area=true&per_page=100", empresa=self.fazenda)
        veio = [t["title"] for t in linhas if t["id"] == self.tarefa]
        self.confere(I_TAREFA, [] if veio == [self.titulo_da_volta] else ["não veio na lista sem área com o título"],
                     "na lista sem área, com o título digitado na volta")

    def ida_conta(self):
        self.espera(120, "a mudança de conta de pagamento", lambda: any(
            m["partner_id"] == self.cliente and m["method"] == "cash"
            for m in self.api("GET", "/payment-account-changes", empresa=self.f)))
        self.confere(I_CONTA, [], "listada em /payment-account-changes")


def rotas(metodo, *caminhos):
    return [(metodo, c) for c in caminhos]


ESCRITAS = {
    "antiga": rotas("post", "/users", "/auth/sessions", "/companies", "/partners", "/products", "/harvests",
                    "/movements", "/contracts", "/fixations", "/board-prices", "/purchases", "/categories", "/titles",
                    "/titles/{id}/not-charged/preview", "/titles/{id}/not-charged", "/manual-tickets", "/tickets",
                    "/scales", "/accounts", "/settlements", "/sharing-links", "/sharing-links/{id}/offers",
                    "/intercompany-payments", "/harvest-closings", "/printable-forms/templates", "/members",
                    "/employees", "/payroll/rubrics", "/payroll/runs")
    + rotas("patch", "/sales/{id}") + rotas("put", "/printable-forms/templates/{id}/draft"),
    "nova": rotas("post", "/grain-debts/waive", "/grain-debts/waivers/{action_id}/reverse", "/grain-debts/charge",
                  "/manual-tickets", "/harvest-closings", "/harvest-closings/{id}/reopen", "/purchases", "/areas",
                  "/tasks", "/payroll/cost-centers", "/employees", "/movements/{id}/reverse")
    + rotas("patch", "/product-aliases/{id}", "/members/{id}", "/withdrawals/{id}", "/tasks/{id}", "/sales/{id}",
            "/discount-aliases/{id}")
    + rotas("post", "/tickets", "/board-prices", "/harvests", "/movements", "/withholding-taxes",
            "/purchase-withholdings/recompute-competence", "/employees/{id}/time-clock/invitation", "/purchases"),
    "volta": rotas("post", "/movements/{id}/reverse", "/partners/{id}/payment-accounts")
    + rotas("patch", "/withdrawals/{id}", "/tickets/{id}", "/members/{id}", "/tasks/{id}")
    + rotas("delete", "/employees/{id}"),
}


def cronometra(passo, nome):
    def roda(self, *args, **kwargs):
        comeco = time.time()
        try:
            return passo(self, *args, **kwargs)
        finally:
            qual = f"{nome} {args[1]}" if nome == "troca" else nome
            self.diz(f"TEMPO {qual}: {time.time() - comeco:.0f} s")
    return roda


def instala():
    r1.ESCRITAS = ESCRITAS
    r1.PADROES.update(padroes(sql_novo(r1.ANTIGA, r1.NOVA)))
    r1.Estado = Estado
    for dono, passos in (
            (r1.Montagem, ("prepara", "escolhe_versoes", "extrai", "confere_fontes", "constroi", "confere_imagens",
                           "limpa")),
            (Estado, ("prepara", "prepara_banco", "sobe", "entra", "cria_dados", "troca", "grava_na_nova",
                      "confere_volta", "duas_vezes", "prova_recusa", "ciclo", "limpa"))):
        for nome in passos:
            setattr(dono, nome, cronometra(com_lugar(getattr(dono, nome)), nome))


def resumo(mont):
    """Uma linha por prova, e os logs que vao no artefato sem nada pessoal."""
    print("\n=== RESULTADO POR PROVA ===", flush=True)
    for dono in (mont, *mont.estados):
        for nome, (certo, detalhe) in dono.itens.items():
            print(f"{'PASSOU' if certo else 'FALHOU'} | {nome} | {dono.esconde(detalhe)}", flush=True)
        for nota in dono.notas:
            if nota.startswith(("TEMPO", "interruptor")):
                print(f"NOTA   | {dono.esconde(nota)}", flush=True)
    if mont.pasta:
        for arquivo in (*mont.pasta.glob("logs/**/*"), *mont.pasta.glob("falha-*.txt")):
            if arquivo.is_file():
                texto = arquivo.read_text(encoding="utf-8", errors="replace")
                for dono in mont.estados:
                    texto = dono.esconde(texto)
                arquivo.write_text(sem_pessoal(texto), encoding="utf-8")


def autoteste():
    chaves = interruptores(
        "pub const A_ACTIVE: bool = false;\nconst B_OPEN: bool = true;\n"
        "export const C_OFFERED: boolean = process.env.X === \"on\";\n"
        "pub const D_OFFERED: bool = false;\nexport const D_OFFERED: boolean = true;\n")
    assert chaves == {"A_ACTIVE": "desligado", "B_OPEN": "ligado", "C_OFFERED": "lido do ambiente",
                      "D_OFFERED": "ligado"}, chaves
    limpo = sem_pessoal('{"name": "Fulano", "holder_name":"Beltrano", "code": "invalid"} x@y.invalid '
                        "529.982.247-25 (14) 99999-9999 ABC1D23 Bearer abc.def {'email': 'a@b.co'}")
    for segredo in ("Fulano", "Beltrano", "x@y", "529.982", "99999", "ABC1D23", "abc.def", "a@b"):
        assert segredo not in limpo, segredo
    assert '"code": "invalid"' in limpo, limpo
    assert padroes("-- x\nALTER TABLE a.b\n  ADD COLUMN c BOOLEAN NOT NULL DEFAULT false,\n"
                   "  ADD COLUMN d JSONB NOT NULL DEFAULT '[]';") == {("a.b", "c"): False, ("a.b", "d"): []}
    fica = "20270125100100 19854690 cde83929-d816-4d68-ad06-b583e2b39a78"
    assert sem_pessoal(fica) == fica
    assert len(set(ESPERAS + NOVOS)) == len(ESPERAS) + len(NOVOS) == 34
    metodos = {metodo for _, metodo in PROVAS_DESLIGADO.values()}
    assert all(callable(getattr(Estado, m, None)) for m in metodos)
    print("autoteste: certo")


def principal():
    if "--autoteste" in sys.argv:
        autoteste()
        return 0
    leitor = argparse.ArgumentParser(add_help=False)
    for nome, padrao in (("--antiga", ANTIGA), ("--nova", NOVA), ("--volta", VOLTA)):
        leitor.add_argument(nome, default=padrao)
    versoes, resto = leitor.parse_known_args()
    sys.argv[1:] = resto
    r1.ANTIGA, r1.NOVA, r1.VOLTA = (resolve(v) for v in (versoes.antiga, versoes.nova, versoes.volta))
    r1.QUANTAS = quantas_migrations(r1.NOVA) - quantas_migrations(r1.ANTIGA)
    print(f"antiga {r1.ANTIGA}\nnova {r1.NOVA}\nvolta {r1.VOLTA}\nmigrations novas: {r1.QUANTAS}", flush=True)
    instala()
    montagens = []
    cria = r1.Montagem.__init__

    def guarda(self, opcoes):
        cria(self, opcoes)
        montagens.append(self)

    r1.Montagem.__init__ = guarda
    comeco = time.time()
    codigo = r1.principal()
    for mont in montagens:
        resumo(mont)
    print(f"TEMPO total: {(time.time() - comeco) / 60:.0f} min; saída {codigo}", flush=True)
    return codigo


if __name__ == "__main__":
    sys.exit(principal())
