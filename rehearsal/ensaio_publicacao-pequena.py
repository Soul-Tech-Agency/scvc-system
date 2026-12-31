#!/usr/bin/env python3
"""Ensaio curto da versão pequena: no ar -> pequena -> no ar -> pequena, no mesmo banco. SO NA NUVEM, dados inventados.

  python3 ensaio_publicacao-pequena.py --autoteste
  python3 ensaio_publicacao-pequena.py --monta api mcp --versoes SHA [SHA] --pasta PASTA_NOVA --saida imagens.tar
  python3 ensaio_publicacao-pequena.py --antiga SHA --nova SHA --imagens PASTA --pasta PASTA_NOVA [--limite-min 30]

Reusa as peças dos ensaios anteriores, na mesma pasta deste arquivo. Ver LEIA.md.
"""
import argparse
import hashlib
import hmac
import importlib.util
import itertools
import json
import re
import shutil
import sys
import threading
import time
import uuid
from collections import Counter
from pathlib import Path

sys.dont_write_bytecode = True
_spec = importlib.util.spec_from_file_location("r7", Path(__file__).resolve().parent / "ensaio_publicacao-r7.py")
r7 = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(r7)
r1, base, Parada, T = r7.r1, r7.base, r7.Parada, r7.T

IMAGENS = "ensaio-pequena"  # o nome delas dentro dos .tar
FILA, AVISOS = 5_000, 4
SEGUNDA, TERCEIRA, QUARTA = "segunda@ensaio.invalid", "terceira@ensaio.invalid", "quarta@ensaio.invalid"
SEGURA = "ALTER TABLE outbox.events ALTER COLUMN next_attempt_at SET DEFAULT now() + interval '1 day'"
SOLTA = "ALTER TABLE outbox.events ALTER COLUMN next_attempt_at SET DEFAULT now()"
PRESO = "next_attempt_at > now() + interval '12 hours'"
# Nenhuma parte do sistema ouve estes, nas duas versões: ficam na tabela.
SEM_ASSINANTE = ("AccountPeriodClosed", "TicketStockResidue", "PurchaseApprovalDecided", "PurchaseApprovalRequested")
SEMENTE = "semente do ensaio"
ULTIMO_AVISO = ("Este é o último aviso deste tipo nas próximas 24 horas. "
                "Se houver outros, eles só aparecem dentro do sistema.")
XML_RECUSADO = "Não foi possível ler o XML da nota. Envie o XML de uma NF-e ou de um CT-e."
CONTAS_DEMAIS = "Muitas contas foram criadas nesta internet na última hora. Tente de novo mais tarde."
PEDIDOS_DEMAIS = "Cada pessoa pede para apagar companhias no máximo 3 vezes em 24 horas. Tente de novo mais tarde."
SEM_CONEXAO = re.compile(r"PoolTimedOut|pool timed out|job will be tried again|job could not get a connection|"
                         r"outbox dispatch failed")
ESPERA_LONGA = "time to acquire exceeded slow threshold"

# ---------- as conferências ----------

NO_AR = (
    (("no ar: chave da balança, pessoas e eventos que ficam esperando",), "prepara_extras"),
)
PEQUENA = (
    (("pequena: cada evento que a versão no ar deixou esperando sai, com um efeito só",), "solta_esperas"),
    (("pequena: entrada por código",), "entra_por_codigo"),
    (("pequena: ticket pela chave da balança entra no estoque uma vez",), "ticket_da_chave"),
    (("pequena: nota importada, e o arquivo guardado igual ao enviado",), "importa_nota"),
    (("pequena: venda com preço gera a conta, e a baixa desconta dela",), "venda_e_baixa"),
    (("pequena: pessoa acrescentada numa companhia recebe o aviso",
      "limite: 5 avisos de um tipo por pessoa e canal em 24 horas, e o 5º diz que é o último"), "avisos"),
    (("limite: registro de pedido com até 50 parâmetros e 512 caracteres por texto",), "registro_do_pedido"),
    (("limite: 100 códigos de troca de contato em 24 horas, somando os canais",), "trocas_de_contato"),
    (("limite: 300 códigos de conta nova por canal em 24 horas",), "contas_no_dia"),
    (("limite: 100 códigos de conta nova por canal em 1 hora, sem segurar o outro canal nem a entrada",),
     "contas_na_hora"),
    (("limite: 3 pedidos de apagar companhia por pessoa em 24 horas, com os cancelados",
      "limite: pedir de novo o código da mesma companhia não conta como outro pedido"), "apagar_companhia"),
    (("limite: nota com 4.096 bytes de marcas com namespace é lida, e com 4.097 não",
      "limite: nota com 16 namespaces declarados é lida, e com 17 não",
      "limite: nota com 5.000 namespaces recebe a resposta em menos de 2 s, com a API respondendo",
      "limite: nota que não se lê, no envio direto, diz o campo e o motivo"), "limites_da_nota"),
    (("20 conexões: código de entrada sai na frente de 5.000 registros",
      "20 conexões: cada registro e cada aviso da fila sai uma vez",
      "20 conexões: a API responde com a fila cheia"), "fila_com_20"),
    (("pequena: a fila termina vazia, sem evento parado",
      "pequena: cada mensagem sai uma vez"), "fim_da_fila"),
)
VOLTA = (
    (("volta: cada evento que a pequena deixou esperando sai, com um efeito só",), "solta_esperas"),
    (("volta: entrada por código",), "entra_por_codigo"),
    (("volta: ticket pela chave da balança entra no estoque uma vez",), "ticket_da_chave"),
    (("volta: baixa desconta da conta",), "outra_baixa"),
)
DE_NOVO = (
    (("pequena de novo: cada evento que a versão no ar deixou esperando sai, com um efeito só",), "solta_esperas"),
    (("10 conexões: código de entrada sai na frente de 5.000 registros",
      "10 conexões: cada registro e cada aviso da fila sai uma vez",
      "10 conexões: a API responde com a fila cheia",
      "10 conexões: eventos e trabalhos do primeiro minuto juntos, sem PoolTimedOut nem \"job will be tried again\""),
     "fila_com_10"),
    (("pequena de novo: a fila termina vazia, sem evento parado",
      "pequena de novo: cada mensagem sai uma vez"), "fim_da_fila"),
    (("limite: 30 contas por endereço em 60 minutos, com os ajustes de produção",), "contas_por_endereco"),
)
DE_CADA_TROCA = ("totais de dinheiro e estoque iguais antes e depois da troca", "nenhuma migration nova",
                 "nenhuma tabela com menos linhas", "/health responde ok")
ROTAS = (
    r7.ESCRITAS["antiga"]
    + r7.rotas("post", "/auth/codes", "/integration-keys", "/me/contact-changes", "/company/purge",
               "/company/purge/cancel", "/invoice-imports", "/invoice-imports/{id}/files",
               "/invoice-imports/{id}/confirm", "/invoices")
    + r7.rotas("get", "/me", "/health", "/stock-balances", "/titles", "/titles/{id}", "/tickets/{id}", "/sales",
               "/sales/{id}", "/invoice-imports/{id}", "/invoices/{id}", "/invoices/{id}/xml", "/settlements/{id}")
    + r7.rotas("patch", "/product-aliases/{id}")
)

# ---------- uma linha por conferência ----------

NUMEROS = itertools.count(1)
diz_como_antes = base.Ensaio.diz


def diz(self, texto):
    for marca, palavra in (("SIM  ", "ok"), ("NÃO  ", "FAIL")):
        if texto.startswith(marca):
            linha = " ".join(self.esconde(texto[len(marca):]).split())
            print(f"{palavra} {next(NUMEROS)} {linha}", flush=True)
            return
    diz_como_antes(self, texto)


base.Ensaio.diz = diz

# ---------- dados inventados ----------

NFE = "http://www.portalfiscal.inf.br/nfe"
EMITENTE, DESTINO = "45723174000110", "11222333000181"


def cpf(n):
    numero = f"{700_000_000 + n:09d}"
    for _ in range(2):
        soma = sum(int(d) * peso for d, peso in zip(numero, range(len(numero) + 1, 1, -1)))
        numero += str(-soma % 11 % 10)
    return numero


def chave_da_nota(numero, dia):
    chave = f"41{dia:%y%m}{EMITENTE}55001{numero:09d}1{numero:08d}"
    resto = sum(int(d) * (2 + i % 8) for i, d in enumerate(reversed(chave))) % 11
    return chave + str(0 if resto < 2 else 11 - resto)


def nota_xml(numero, dia, mais=""):
    return (f'<?xml version="1.0" encoding="UTF-8"?><NFe xmlns="{NFE}"><infNFe versao="4.00" '
            f'Id="NFe{chave_da_nota(numero, dia)}"><ide><cUF>41</cUF><mod>55</mod><serie>1</serie>'
            f"<nNF>{numero}</nNF><dhEmi>{dia}T08:00:00-03:00</dhEmi><tpNF>1</tpNF><tpAmb>1</tpAmb></ide>"
            f"<emit><CNPJ>{EMITENTE}</CNPJ><xNome>Fornecedor Inventado</xNome></emit>"
            f"<dest><CNPJ>{DESTINO}</CNPJ><xNome>Cerealista Ensaio Um</xNome></dest>"
            "<total><ICMSTot><vNF>1234.56</vNF></ICMSTot></total>"
            f"<infAdic>{mais}</infAdic></infNFe></NFe>").encode()


def com_bytes(alvo):
    """Um elemento a mais: a soma das marcas com namespace, com a da raiz, dá o alvo."""
    antes, depois = 'obs xmlns:e="urn:ensaio" texto="', '"/'
    sobra = alvo - len(f'NFe xmlns="{NFE}"') - len(antes) - len(depois)
    return f"<{antes}{'x' * sobra}{depois}>"


def com_namespaces(quantos):
    """Elementos a mais, com um namespace cada: a raiz já declara o primeiro."""
    return "".join(f'<obs xmlns:e="urn:ensaio:{n}"/>' for n in range(quantos - 1))


def multiparte(campo, arquivo, dados):
    limite = uuid.uuid4().hex
    cabeca = (f'--{limite}\r\nContent-Disposition: form-data; name="{campo}"; filename="{arquivo}"\r\n'
              "Content-Type: application/xml\r\n\r\n")
    return f"multipart/form-data; boundary={limite}", cabeca.encode() + dados + f"\r\n--{limite}--\r\n".encode()


# ---------- o log da api ----------

COR = re.compile(r"\x1b\[[0-9;]*m")
COMECO = re.compile(r"\d{4}-\d\d-\d\dT\S+Z\s+(?:TRACE|DEBUG|INFO|WARN|ERROR)\b")
MENSAGEM = re.compile(r"development message, not sent\b.*?\btemplate=(\w+)\s+destination=(\S+)", re.S)
TRABALHO = re.compile(r'\bjob\{job="?(\w+)"?.*\bjob (?:finished|recovered)\b')


def registros(texto):
    """[[hora, texto]] do log do Docker, com as linhas de um mesmo registro juntas."""
    saida = []
    for linha in COR.sub("", texto).split("\n"):
        hora, _, resto = linha.rstrip("\r").partition(" ")
        if COMECO.match(resto):
            saida.append([base.Ensaio.instante(hora) or 0, resto])
        elif saida and hora:
            saida[-1][1] += "\n" + resto
    return saida


# ---------- registro de imagens ou rede fora do ar (do ensaio 9) ----------

TENTATIVAS, ESPERA = 3, 60  # segundos
REDE = re.compile(r"unexpected status|(?<![\w.:])(?:429|50[234])(?![\w:]|\.\d)|TLS handshake timeout|i/o timeout|"
                  r"connection reset|ECONNRESET", re.I)
COMPILACAO = re.compile(r"could not compile|build failed|Failed to compile|Type error:")


def baixa_imagem(comando):
    return comando[:2] == ["docker", "build"] or (
        comando[:2] == ["docker", "compose"] and ("up" in comando or "run" in comando))


def insiste(roda):
    """Registro de imagens ou rede fora do ar: tenta de novo, e diz. Erro de compilação para na hora."""
    def com_tentativas(self, comando, **resto):
        for tentativa in range(1, TENTATIVAS + 1):
            try:
                return roda(self, comando, **resto)
            except Parada as erro:
                texto, registro = str(erro), resto.get("registro")
                if tentativa == TENTATIVAS or not baixa_imagem(comando) or not (
                        " saiu com " in texto and REDE.search(texto)):
                    raise
                if COMPILACAO.search((self.pasta / "logs" / registro).read_text(encoding="utf-8")
                                     if registro else texto):
                    raise
                linha = [linha for linha in texto.splitlines() if REDE.search(linha)][-1].strip()
                self.nota(f"{registro or 'compose'}: tentativa {tentativa} de {TENTATIVAS} caiu no registro de imagens "
                          f"ou na rede; de novo em {ESPERA} s: {linha[:300]}")
                r1.PARAR.wait(ESPERA)
    return com_tentativas


# ---------- as versões e as imagens ----------

MONTAGENS = []


class Montagem(r1.Montagem):
    """As duas versões, com as imagens já montadas por outra máquina."""

    escreve = base.Ensaio.escreve
    de_onde = None

    def __init__(self, opcoes):
        super().__init__(opcoes)
        MONTAGENS.append(self)

    def escolhe_versoes(self):
        o = self.opcoes
        o.antiga, o.nova, o.volta, o.ida = r1.ANTIGA, r1.NOVA, None, None
        base.Ensaio.escolhe_versoes(self)
        self.itens = {nome: item for nome, item in self.itens.items() if not nome.startswith("[")}

    def confere_fontes(self):
        for versao in ("antiga", "nova"):
            caminhos = json.loads(self.git("show", f"{self.versoes[versao]}:backend/openapi.json"))["paths"]
            faltam = [f"{metodo} {rota}" for metodo, rota in ROTAS if metodo not in caminhos.get(rota, {})]
            if faltam:
                raise Parada(f"a {versao} não tem as rotas de que o ensaio depende: {', '.join(faltam)}")

    def constroi(self):
        pacotes = sorted(Path(self.de_onde).rglob("*.tar"))
        for pacote in pacotes:
            self.docker("load", "-i", pacote, prazo=600)
        self.diz(f"{len(pacotes)} pacotes de imagens carregados")
        for arvore in self.arvores:
            for servico in base.SERVICOS:
                carregada, desta = f"{IMAGENS}-{servico}:{arvore[:12]}", self.imagem(servico, arvore)
                self.docker("tag", carregada, desta)
                self.imagens += [desta, carregada]

    def confere_imagens(self):
        programas = set()
        for arvore in self.arvores:
            outras = [servico for servico in base.SERVICOS if arvore != self.docker(
                "image", "inspect", "-f", '{{index .Config.Labels "ensaio.arvore"}}',
                self.imagem(servico, arvore)).strip()]
            programa = self.tira_da_imagem("api", arvore, "/usr/local/bin/app").read_bytes()
            programas.add(hashlib.sha256(programa).hexdigest())
            self.marca(f"imagens da {arvore[:12]} com o conteúdo certo", not outras,
                       f"de outra árvore: {', '.join(outras)}" if outras else "api, mcp e web montadas desta árvore")
        self.marca("imagens diferentes entre as versões", len(programas) == len(self.arvores),
                   f"{len(programas)} programas da api em {len(self.arvores)} versões")
        shutil.rmtree(self.pasta / "conteudo")


# ---------- o ensaio ----------

class Estado(r7.Estado):
    trabalha = r7.EstadoR1.trabalha

    def prepara(self):
        self.recusadas, self.sem_data, self.presos, self.lidos, self.ultimas = set(), set(), {}, [], []
        self.outros, self.esperas, self.moldes, self.inventadas, self.rodada, self.numero = {}, {}, {}, 0, 0, 0
        r7.EstadoR1.prepara(self)
        ficam = {self.item(f"{passo}: {conferencia}") for passo, _, _ in self.passos
                 for conferencia in base.CONFERENCIAS} | {self.item("dados criados na antiga"),
                                                          "limpeza só do que o ensaio criou"}
        self.itens = {nome: item for nome, item in self.itens.items() if nome in ficam}
        for passo, _, _ in self.passos:
            for nome in DE_CADA_TROCA:
                self.planeja(self.item(f"{passo}: {nome}"))
        for etapa in (NO_AR, PEQUENA, VOLTA, DE_NOVO):
            for nomes, _ in etapa:
                for nome in nomes:
                    self.planeja(self.item(nome))
        self.escreve()

    # ---------- ajustes do servidor ----------

    def inventa_ambiente(self):
        """As mensagens vão para o log da api, e os arquivos para o armazenamento deste compose."""
        super().inventa_ambiente()
        arquivo = self.pasta / "override.yml"
        arquivo.write_text(arquivo.read_text().replace(
            "  api:\n", "  api:\n    environment:\n      APP_ENV: ${ENSAIO_AMBIENTE:?}\n", 1))
        self.muda_ambiente(ENSAIO_AMBIENTE="development", S3_ENDPOINT="http://rustfs:9000",
                           DATABASE_MAX_CONNECTIONS="20")

    def muda_ambiente(self, **ajustes):
        arquivo = self.pasta / "env"
        ficam = [linha for linha in arquivo.read_text().splitlines() if linha.split("=", 1)[0] not in ajustes]
        arquivo.write_text("\n".join(ficam + [f"{nome}={valor}" for nome, valor in ajustes.items()]) + "\n")

    def ambiente_da_api(self):
        linhas = self.docker("inspect", "-f", "{{range .Config.Env}}{{println .}}{{end}}", self.conteiner("api"))
        return dict(linha.split("=", 1) for linha in linhas.splitlines() if "=" in linha)

    def comecou(self):
        """A hora em que a api que está no ar começou."""
        return self.instante(self.docker("inspect", "-f", "{{.State.StartedAt}}", self.conteiner("api")).strip())

    def recria_api(self, rotulo, **ajustes):
        """Só a api sobe de novo, com estes ajustes, no mesmo banco."""
        self.muda_ambiente(**ajustes)
        self.compose(self.no_ar, "up", "-d", "--no-build", "--no-deps", "api", prazo=300, registro=f"{rotulo}-up.txt")
        api = self.conteiner("api")
        self.segue_log(rotulo, "api", api)
        self.espera(180, "a api saudável", lambda: self.docker(
            "inspect", "-f", "{{.State.Health.Status}}", api).strip() == "healthy")
        return api

    # ---------- pedidos ----------

    def http(self, servico, metodo, caminho, corpo=None, cabecalhos=None, prazo=30):
        todos = {**(cabecalhos or {}), **self.outros}
        return super().http(servico, metodo, caminho, corpo, {n: v for n, v in todos.items() if v is not None}, prazo)

    def com(self, cabecalhos, pedido):
        """Faz o pedido com estes cabeçalhos no lugar dos de sempre; None tira o cabeçalho."""
        antes, self.outros = self.outros, cabecalhos
        try:
            return pedido()
        finally:
            self.outros = antes

    def manda_arquivo(self, empresa, caminho, campo, dados):
        """(código, "data" da resposta; o corpo inteiro quando não há)."""
        tipo, corpo = multiparte(campo, "nota.xml", dados)
        codigo, _, texto = self.http("api", "POST", caminho, corpo, {
            "Origin": base.SITE, "X-Forwarded-For": "203.0.113.7", "Cookie": self.sessao, "X-Company-Id": empresa,
            "Content-Type": tipo})
        veio = json.loads(texto)
        return codigo, veio.get("data", veio)

    def pede_conta(self, endereco, canal="email", contato=None):
        """Uma conta nova, com dados que nunca se repetem: (código, corpo)."""
        self.inventadas += 1
        n = self.inventadas
        return self.com({"Cookie": None, "X-Forwarded-For": endereco}, lambda: self.pede(None, "POST", "/users", {
            "name": "Pessoa Inventada", "document": cpf(n), "email": contato or f"conta{n}@ensaio.invalid",
            "phone": f"(14) 96000-{n:04d}", "confirmation_channel": canal}))

    def conta_nova(self, endereco, canal="email", contato=None):
        codigo, corpo = self.pede_conta(endereco, canal, contato)
        if codigo != 201:
            raise Parada(f"POST /users respondeu {codigo}: {json.dumps(corpo)[:300]}")
        return corpo["data"]["id"]

    def codigo_de(self, quem, finalidade):
        guardado = self.espera(60, "o código no banco", lambda: self.sql(
            f"SELECT code_hash FROM auth.login_codes WHERE user_id = '{quem}' AND purpose = '{finalidade}' "
            "AND used_at IS NULL ORDER BY created_at DESC LIMIT 1"), passo=0.5)[0][0]
        for codigo in (f"{n:06d}" for n in range(1_000_000)):
            if hmac.digest(self.chave_dos_codigos, codigo.encode(), "sha256").hex() == guardado:
                return codigo
        raise Parada("nenhum código de 6 dígitos bate com o guardado")

    def abre_sessao(self, contato, codigo):
        _, cabeca, _ = self.com({"Cookie": None, "X-Forwarded-For": "198.51.100.6"}, lambda: self.api(
            "POST", "/auth/sessions", {"contact": contato, "code": codigo}, inteiro=True))
        sessao = cabeca["Set-Cookie"].split(";")[0]
        self.segredos.append(sessao.split("=", 1)[1])
        return sessao

    def mais_uma_pessoa(self, contato):
        quem = self.conta_nova("198.51.100.7", contato=contato)
        self.abre_sessao(contato, self.codigo_de(quem, "sign_up"))
        self.espera(60, "a pessoa confirmada", lambda: self.sql(
            f"SELECT 1 FROM party.users WHERE id = '{quem}' AND confirmed_at IS NOT NULL"), passo=0.5)
        return quem

    def acrescenta(self, contato, empresa):
        return self.com({"X-Forwarded-For": "198.51.100.8"}, lambda: self.api("POST", "/members", {
            "contact": contato, "role": "restricted", "permissions": ["partner:read"]}, empresa=empresa))["user_id"]

    def esquece_codigos(self):
        self.sql("UPDATE auth.login_codes SET created_at = created_at - interval '2 hours' "
                 f"WHERE user_id = '{self.pessoa}'")

    def pede_codigo(self, prazo=60):
        """Pede um código de entrada e espera a mensagem sair: (segundos, instante em que saiu)."""
        self.esquece_codigos()
        comeco = time.time()
        self.com({"Cookie": None, "X-Forwarded-For": "198.51.100.5"}, lambda: self.api(
            "POST", "/auth/codes", {"contact": "pessoa@ensaio.invalid"}, aceita=(202,)))
        saiu = float(self.espera(prazo, "o código de entrada sair", lambda: self.sql(
            "SELECT extract(epoch FROM sent_at) FROM notification.deliveries WHERE template = 'login_code' "
            f"AND user_id = '{self.pessoa}' AND sent_at > to_timestamp({comeco:.6f})"), passo=0.5)[0][0])
        return saiu - comeco, saiu

    def com_gente_usando(self, passo):
        """Quatro telas são abertas sem parar enquanto o passo corre: (o que ele deu, [(segundos, código, tela)])."""
        fim, vieram, empresa = threading.Event(), [], self.empresas[0]
        cabecalhos = {"Origin": base.SITE, "X-Forwarded-For": "203.0.113.8", "Cookie": self.sessao,
                      "X-Company-Id": empresa}

        def usa(tela):
            while not fim.is_set():
                comeco = time.time()
                try:
                    codigo = base.Ensaio.http(self, "api", "GET", tela, None, cabecalhos)[0]
                except Exception as erro:
                    codigo = type(erro).__name__
                vieram.append((time.time() - comeco, codigo, tela.split("?")[0]))
                fim.wait(0.25)

        telas = ("/me", f"/stock-balances?product_id={self.produto2[empresa][0]}", "/titles?per_page=20", "/health")
        fios = [threading.Thread(target=usa, args=(tela,), daemon=True) for tela in telas]
        for fio in fios:
            fio.start()
        try:
            feito = passo()
        finally:
            fim.set()
            for fio in fios:
                fio.join()
        return feito, vieram

    @staticmethod
    def responde(vieram, minimo=20):
        """([erros], detalhe) das telas abertas: todas 200, e nenhuma com 5 s ou mais."""
        outras = Counter((codigo, tela) for _, codigo, tela in vieram if codigo != 200)
        segundos, _, tela = max(vieram, key=lambda v: v[0], default=(0, 0, "nenhuma"))
        erros = [f"{n} respostas {codigo} em {tela}" for (codigo, tela), n in outras.most_common(5)]
        if len(vieram) < minimo:
            erros.append(f"menos de {minimo} respostas")
        if segundos >= 5:
            erros.append("uma levou 5 s ou mais")
        return erros, f"{len(vieram)} respostas, a mais lenta em {segundos:.1f} s ({tela})"

    # ---------- banco ----------

    def foto(self):
        """Todas as linhas das áreas de dados, por chave primária, numa consulta só."""
        tabelas = self.sql("""
            SELECT n.nspname || '.' || c.relname, coalesce((
              SELECT string_agg(a.attname, ',' ORDER BY a.attnum)
              FROM pg_index i JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum = ANY (i.indkey)
              WHERE i.indrelid = c.oid AND i.indisprimary), '')
            FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
            WHERE c.relkind IN ('r', 'p') AND NOT c.relispartition AND c.relname NOT IN ('_sqlx_migrations', 'inbox')
              AND (n.nspname IN ('finance', 'inventory', 'weighing', 'party', 'staff', 'procurement', 'farming',
                                 'payroll', 'printable_forms', 'tasks', 'fiscal', 'drying')
                   OR (n.nspname = 'data_export' AND c.relname IN ('company_exports', 'export_files')))
            ORDER BY 1""")
        chaves = {linha[0]: linha[1].split(",") if len(linha) > 1 and linha[1] else None for linha in tabelas}
        foto = {}
        for tabela, corpo in self.sql(" UNION ALL ".join(
                f"SELECT '{t}', coalesce(jsonb_agg(to_jsonb(t)), '[]')::text FROM {t} t" for t in chaves)):
            chave = chaves[tabela]
            foto[tabela] = {json.dumps([linha[c] for c in chave] if chave else linha, sort_keys=True): linha
                            for linha in json.loads(corpo)}
        return foto

    def linhas_por_tabela(self):
        tabelas = [t for t, in self.sql(
            "SELECT n.nspname || '.' || c.relname FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace "
            "WHERE c.relkind IN ('r', 'p') AND NOT c.relispartition AND n.nspname <> 'information_schema' "
            "AND n.nspname NOT LIKE 'pg\\_%' ORDER BY 1")]
        return {t: int(n) for t, n in self.sql(" UNION ALL ".join(
            f"SELECT '{t}', count(*) FROM {t}" for t in tabelas))}

    def fila_vazia(self, prazo):
        """Espera a fila acabar, fora o que o ensaio segura e os tipos que ninguém ouve."""
        limite = time.time() + prazo
        while restam := self.sql(
                "SELECT event_type, count(*), max(attempts), count(failed_at) FROM outbox.events "
                f"WHERE NOT {PRESO} AND event_type NOT IN ({', '.join(map(repr, SEM_ASSINANTE))}) "
                "GROUP BY 1 ORDER BY 2 DESC"):
            if time.time() > limite:
                raise Parada(f"ficou na fila (tipo, quantos, tentativas, falhados): {restam[:5]}")
            time.sleep(0.5)

    def semeia(self, finalidade, quantos, idade):
        """Códigos inventados desta finalidade, por e-mail, pedidos há este tempo."""
        self.sql("INSERT INTO auth.login_codes (id, user_id, purpose, channel, destination, code_hash, expires_at, "
                 f"created_at) SELECT gen_random_uuid(), gen_random_uuid(), '{finalidade}', 'email', "
                 f"'semente@ensaio.invalid', '{SEMENTE}', now() - interval '{idade}' + interval '10 minutes', "
                 f"now() - interval '{idade}' FROM generate_series(1, {quantos})")

    def tira_sementes(self):
        self.sql(f"DELETE FROM auth.login_codes WHERE code_hash = '{SEMENTE}'")

    def registros_da_api(self):
        time.sleep(3)  # o que o Docker ainda não escreveu no arquivo
        return registros(self.seguidos[self.conteiner("api")].read_text(errors="replace"))

    # ---------- a fila ----------

    @staticmethod
    def copias(rotulo, ate, de=1):
        return f"SELECT md5('{rotulo} ' || n)::uuid FROM generate_series({de}, {ate}) n"

    def copia(self, tipo, rotulo, ate, de=1, **trocas):
        """Cópias de um evento de verdade, cada uma com o seu número e o seu pedido."""
        molde = self.moldes[tipo].replace("'", "''")
        corpo = "jsonb_set(jsonb_set(m.corpo, '{id}', to_jsonb(c.id)), '{request_id}', to_jsonb(c.pedido))"
        for campo, valor in trocas.items():
            corpo = f"jsonb_set({corpo}, '{{payload,{campo}}}', {valor})"
        self.sql(f"INSERT INTO outbox.events (id, event_type, payload) SELECT c.id, '{tipo}', {corpo} FROM "
                 f"(SELECT md5('{rotulo} ' || n)::uuid AS id, md5('pedido {rotulo} ' || n)::uuid AS pedido "
                 f"FROM generate_series({de}, {ate}) n) c, (SELECT '{molde}'::jsonb AS corpo) m; NOTIFY outbox;")

    def copia_aviso(self, rotulo, quantos, quem, empresa):
        nome = self.sql(f"SELECT name FROM party.companies WHERE id = '{empresa}'")[0][0].replace("'", "''")
        self.copia("MemberAdded", rotulo, quantos, user_id=f"to_jsonb('{quem}'::text)",
                   company_id=f"to_jsonb('{empresa}'::text)", company_name=f"to_jsonb('{nome}'::text)")

    def esquece_avisos(self, quem):
        self.sql("UPDATE notification.deliveries SET sent_at = sent_at - interval '2 days' "
                 f"WHERE user_id = '{quem}' AND template = 'member_added'")

    def enche_a_fila(self, rotulo, cheia_ate=0):
        """5.000 registros de pedido e 4 avisos esperando, um código pedido atrás deles, e as telas abertas.

        cheia_ate: até esta hora entram mais registros quando a fila passa da metade.
        """
        rota, postos = f"/ensaio/{rotulo}", 0
        self.esquece_avisos(self.quarta)

        def mais(quantos):
            nonlocal postos
            self.copia("RequestHandled", rotulo, postos + quantos, postos + 1, request_id="to_jsonb(c.pedido)",
                       route=f"to_jsonb('{rota}'::text)")
            postos += quantos

        def passo():
            mais(FILA)
            self.copia_aviso(f"aviso {rotulo}", AVISOS, self.quarta, self.empresas[1])
            pedido = self.pede_codigo(300)
            while time.time() < cheia_ate:
                if self.conta_linhas(f"outbox.events WHERE event_type = 'RequestHandled' AND NOT {PRESO}") < FILA / 2:
                    mais(FILA // 2)
                time.sleep(0.5)
            self.fila_vazia(300)
            return pedido

        self.fila_vazia(90)
        comeco = time.time()
        (segundos, saiu), telas = self.com_gente_usando(passo)
        restavam, acabou = self.sql(
            f"SELECT count(*) FILTER (WHERE processed_at > to_timestamp({saiu:.6f})), extract(epoch FROM "
            f"max(processed_at)) FROM audit.inbox WHERE event_id IN ({self.copias(rotulo, postos)})")[0]
        gravados, pedidos = map(int, self.sql(
            f"SELECT count(*), count(DISTINCT request_id) FROM audit.request_records WHERE route = '{rota}'")[0])
        avisos = self.copias(f"aviso {rotulo}", AVISOS)
        tratados, enviados = (self.conta_linhas(f"notification.{tabela} WHERE event_id IN ({avisos})")
                              for tabela in ("inbox", "deliveries"))
        self.trecho = comeco, float(acabou)
        saida = (segundos, int(restavam),
                 f"saiu em {segundos:.1f} s, com {restavam} de {postos} registros ainda na fila; a fila inteira levou "
                 f"{float(acabou) - comeco:.0f} s")
        uma_vez = ([] if (gravados, pedidos, tratados, enviados) == (postos, postos, AVISOS, AVISOS) else ["não bate"],
                   f"{postos} registros postos: {gravados} gravados, de {pedidos} pedidos; {AVISOS} avisos: {tratados} "
                   f"tratados, {enviados} enviados")
        return saida, uma_vez, self.responde(telas)

    def na_frente(self, rotulo, cheia_ate=0):
        (segundos, restavam, detalhe), uma_vez, telas = self.enche_a_fila(rotulo, cheia_ate)
        erros = [] if segundos <= 10 and restavam else ["devia sair em até 10 s e com registros ainda na fila"]
        return [(erros, detalhe), uma_vez, telas]

    def fila_com_20(self):
        ajuste = self.ambiente_da_api()["DATABASE_MAX_CONNECTIONS"]
        if ajuste != "20":
            raise Parada(f"a api está com {ajuste} conexões, e não 20")
        return self.na_frente("vinte")

    def fila_com_10(self):
        """A api começa com 10 conexões, e a fila está cheia quando chega o primeiro minuto, a hora dos trabalhos."""
        self.recria_api("dez-conexoes", DATABASE_MAX_CONNECTIONS="10")
        ajuste, comecou = self.ambiente_da_api()["DATABASE_MAX_CONNECTIONS"], self.comecou()
        if ajuste != "10":
            raise Parada(f"a api está com {ajuste} conexões, e não 10")
        time.sleep(max(0, comecou + 45 - time.time()))
        provas = self.na_frente("dez", cheia_ate=comecou + 75)
        return [*provas, self.trabalhos_e_eventos(*self.trecho)]

    def trabalhos_e_eventos(self, comeco, fim):
        """Os trabalhos que terminaram com a fila andando, e o que o log diz de conexão desde que a api subiu."""
        log = self.registros_da_api()
        feitos = sorted({achado[1] for quando, texto in log if comeco <= quando <= fim
                         and (achado := TRABALHO.search(texto))})
        vezes = Counter(achado for _, texto in log for achado in set(SEM_CONEXAO.findall(texto)))
        lentas = sum(ESPERA_LONGA in texto for _, texto in log)
        erros = [f"{n} vez(es) no log: {texto}" for texto, n in vezes.most_common()]
        if vezes:  # com o motivo que o trabalho deu
            erros += [f"linha: {texto[:400]}" for _, texto in log
                      if SEM_CONEXAO.search(texto) or "job failed" in texto][:6]
        if len(feitos) < 8:
            erros.append("menos de 8 trabalhos terminaram com a fila andando: não prova nada")
        return erros, (f"{len(feitos)} trabalhos terminaram com a fila andando ({', '.join(feitos)}); esperas de "
                       f"conexão acima de 2 s: {lentas}")

    def fim_da_fila(self):
        self.fila_vazia(120)
        inicio = self.comecou()
        inboxes = [e for e, in self.sql("SELECT schemaname FROM pg_tables WHERE tablename = 'inbox'")]
        tipos = sorted({quem.split(".")[-1] for quem, in self.sql(" UNION ".join(
            f"SELECT subscriber FROM {e}.inbox WHERE processed_at >= to_timestamp({inicio:.6f})" for e in inboxes))})
        parados = self.sql("SELECT event_type, attempts FROM outbox.events WHERE failed_at IS NOT NULL")
        mensagens = [achado for _, texto in self.registros_da_api() if (achado := MENSAGEM.search(texto))]
        no_log = Counter(achado[1] for achado in mensagens)
        no_banco = Counter({modelo: int(n) for modelo, n in self.sql(
            f"SELECT template, count(*) FROM notification.deliveries WHERE sent_at >= to_timestamp({inicio:.6f}) "
            "GROUP BY 1")})
        return [
            ([f"falhados: {parados[:5]}"] if parados else [],
             f"{len(tipos)} tipos de evento passaram desde que a api subiu: {', '.join(tipos)}"),
            ([] if no_log == no_banco and no_log else [f"no banco: {dict(no_banco)}"],
             f"mensagens que saíram, por tipo: {dict(sorted(no_log.items()))}"),
        ]

    # ---------- o que fica esperando para a versão seguinte ----------

    def deixa_esperando(self, contato, empresa):
        """Uma saída, um ticket digitado, uma pessoa acrescentada e uma conta nova, com os eventos por enviar."""
        self.fila_vazia(90)
        self.rodada += 1
        quem = self.sql(f"SELECT id FROM party.users WHERE email = '{contato}'")[0][0]
        self.esquece_avisos(quem)
        self.sql(SEGURA)
        try:
            saida = self.movimento("exit", T, counterparty_id=self.cliente)
            digitado = self.manual(f"VWX{self.rodada}Y23", 41_000)
            self.acrescenta(contato, empresa)
            conta = self.conta_nova("198.51.100.9")
        finally:
            self.sql(SOLTA)
        aviso = self.sql(f"SELECT id FROM outbox.events WHERE event_type = 'MemberAdded' AND {PRESO} "
                         f"AND payload->'payload'->>'user_id' = '{quem}'")[0][0]
        for nome, objeto, efeitos in (
                ("saída", saida, [f"finance.sales WHERE movement_id = '{saida}'"]),
                ("ticket digitado", digitado,
                 [f"inventory.movements WHERE origin = 'ticket' AND origin_id = '{digitado}'"]),
                ("pessoa acrescentada", aviso,
                 [f"notification.deliveries WHERE event_id = '{aviso}' AND template = 'member_added'"]),
                ("conta nova", conta,
                 [f"auth.login_codes WHERE user_id = '{conta}' AND purpose = 'sign_up'",
                  f"notification.deliveries WHERE user_id = '{conta}' AND template = 'sign_up_code'"])):
            self.segura(nome, objeto)
            self.esperas[nome] = efeitos

    def solta_esperas(self):
        """Tudo o que a versão anterior deixou na fila sai agora, e cada um deixa um efeito só."""
        esperas, self.esperas = self.esperas, {}
        falhados = [i for i, in self.sql("SELECT id FROM outbox.events WHERE failed_at IS NOT NULL")]
        self.sql("UPDATE outbox.events SET next_attempt_at = now() WHERE failed_at IS NULL")
        for evento in falhados:
            self.docker("exec", self.conteiner("api"), "/usr/local/bin/app", "requeue-failed", "--id", evento)
        if r7.ESPERAS[4] in esperas:
            apelido = self.sql(f"SELECT id FROM weighing.product_aliases WHERE company_id = '{self.f}' "
                               "AND external_id = 'desconhecido'")[0][0]
            self.api("PATCH", f"/product-aliases/{apelido}", {"product_id": self.produto()}, empresa=self.f)
        assinantes = set()
        for nome, efeitos in esperas.items():
            if nome in self.presos:
                assinantes.update(self.processado(nome).split(", "))
            for onde in efeitos:
                self.espera(180, f"o efeito de: {nome}", lambda: self.conta_linhas(onde), passo=1)
        self.fila_vazia(90)
        time.sleep(6)
        contas = {(nome, onde): self.conta_linhas(onde) for nome, efeitos in esperas.items() for onde in efeitos}
        erros = [f"{nome}: {quantos} efeitos, e não 1" for (nome, _), quantos in contas.items() if quantos != 1]
        if not esperas:
            erros.append("nada tinha ficado esperando")
        return [(erros, f"{len(esperas)} esperas ({len(falhados)} falhada antes), {len(contas)} efeitos conferidos; "
                        f"assinantes: {', '.join(sorted(assinantes))}")]

    # ---------- na versão no ar ----------

    def prepara_extras(self):
        self.chave_da_balanca = self.api("POST", "/integration-keys", {
            "name": "Programa da balança", "permissions": ["ticket:create"]}, empresa=self.f, inteiro=True)[2]["key"]
        self.segredos.append(self.chave_da_balanca)
        self.terceira, self.quarta = (self.mais_uma_pessoa(contato) for contato in (TERCEIRA, QUARTA))
        self.acrescenta(QUARTA, self.empresas[1])
        for n, efeito in self.efeitos().items():
            self.esperas[r7.ESPERAS[n]] = [efeito()]
        self.deixa_esperando(SEGUNDA, self.empresas[1])
        for tipo in ("RequestHandled", "MemberAdded"):
            self.moldes[tipo] = self.sql(f"SELECT payload::text FROM outbox.events WHERE event_type = '{tipo}' "
                                         f"AND {PRESO} LIMIT 1")[0][0]
        return [([], f"{len(self.esperas)} ficam esperando: {'; '.join(self.esperas)}")]

    # ---------- o uso de todo dia ----------

    def entra_por_codigo(self):
        entregas = f"notification.deliveries WHERE user_id = '{self.pessoa}' AND template = 'login_code'"
        antes = self.conta_linhas(entregas)
        segundos, _ = self.pede_codigo()
        self.sessao = self.abre_sessao("pessoa@ensaio.invalid", self.codigo_de(self.pessoa, "login"))
        erros = [] if self.api("GET", "/me")["id"] == self.pessoa else ["a sessão é de outra pessoa"]
        if (enviados := self.conta_linhas(entregas) - antes) != 1:
            erros.append(f"{enviados} códigos enviados, e não 1")
        return [(erros, f"código enviado em {segundos:.1f} s, e a sessão é da pessoa")]

    def ticket_da_chave(self):
        antes = self.saldo("wheat")
        ticket = self.com({"Authorization": f"Bearer {self.chave_da_balanca}", "Cookie": None, "Origin": None,
                           "X-Company-Id": None}, lambda: self.balanca_manda("wheat", "inbound", 31_000))
        self.espera_estoque(ticket, "posted")
        movimentos = self.um_efeito(f"inventory.movements WHERE origin = 'ticket' AND origin_id = '{ticket}'")
        entrou = self.saldo("wheat") - antes
        self.caminhos.append((self.f, f"/tickets/{ticket}"))
        return [([] if (movimentos, entrou) == (1, 16 * T) else ["devia ser 1 movimento de 16 t"],
                 f"{movimentos} movimento, {entrou / T:g} t a mais no saldo")]

    def outra_nota(self, mais=""):
        self.numero += 1
        return nota_xml(self.numero, self.hoje, mais)

    def importa_nota(self):
        e, enviado = self.empresas[0], self.outra_nota()
        lote = self.api("POST", "/invoice-imports", empresa=e)["id"]
        codigo, linha = self.manda_arquivo(e, f"/invoice-imports/{lote}/files", "file", enviado)
        if (codigo, linha.get("status")) != (201, "analysed"):
            raise Parada(f"a nota respondeu {codigo}: {json.dumps(linha)[:300]}")
        visto = self.api("GET", f"/invoice-imports/{lote}", empresa=e)["analysis_sha256"]
        final, = self.api("POST", f"/invoice-imports/{lote}/confirm", {"analysis_sha256": visto, "items": [
            {"file_id": linha["id"], "action": "import", "keep_unverified_signature": True}]}, empresa=e)["summary"]
        if final["status"] != "imported":
            raise Parada(f"a nota ficou {final['status']} {final['result_code']}")
        codigo, _, guardado = self.http("api", "GET", f"/invoices/{final['invoice_id']}/xml", None, {
            "Origin": base.SITE, "X-Forwarded-For": "203.0.113.7", "Cookie": self.sessao, "X-Company-Id": e})
        nota = self.api("GET", f"/invoices/{final['invoice_id']}", empresa=e)
        self.caminhos.append((e, f"/invoices/{final['invoice_id']}"))
        erros = [] if (codigo, guardado) == (200, enviado) else [f"o arquivo voltou diferente ({codigo})"]
        if nota["total"] != 123_456:
            erros.append(f"total {nota['total']}, e não 123456")
        return [(erros, f"{len(enviado)} bytes iguais, total de 123456 centavos")]

    def venda_e_baixa(self):
        e = self.empresas[0]
        venda = self.venda_nova("LMN1P23", 12_000)
        self.api("PATCH", f"/sales/{venda}", {"price_per_sack": 13_000}, empresa=e)
        contas = [i for i, in self.sql("SELECT id FROM finance.titles WHERE origin = 'sale' "
                                       f"AND origin_id = '{venda}' AND deleted_at IS NULL")]
        if len(contas) != 1:
            raise Parada(f"a venda gerou {len(contas)} contas")
        self.conta_da_venda, = contas
        self.caminhos += [(e, f"/sales/{venda}"), (e, f"/titles/{self.conta_da_venda}")]
        # 12.000 kg são 200 sacas de R$ 130,00.
        aberto = self.api("GET", f"/titles/{self.conta_da_venda}", empresa=e)["open_amount"]
        erros, detalhe = self.outra_baixa()[0]
        return [(erros + ([] if aberto == 2_600_000 else [f"a conta nasceu com {aberto}, e não 2600000"]), detalhe)]

    def outra_baixa(self):
        e, valor, conta = self.empresas[0], 700_000, self.conta_da_venda
        antes = self.api("GET", f"/titles/{conta}", empresa=e)
        baixa = self.api("POST", "/settlements", {
            "title_id": conta, "version": antes["version"], "installment_number": 1,
            "account_id": self.conta_de(e, "Caixa Ensaio"), "amount": valor, "settled_on": self.hoje.isoformat()},
            empresa=e)["id"]
        aberto = self.api("GET", f"/titles/{conta}", empresa=e)["open_amount"]
        lancados = self.sql("SELECT amount FROM finance.transactions WHERE origin = 'settlement' "
                            f"AND origin_id = '{baixa}' AND deleted_at IS NULL")
        self.caminhos.append((e, f"/settlements/{baixa}"))
        certo = aberto == antes["open_amount"] - valor and lancados == [[str(valor)]]
        return [([] if certo else [f"lançamentos da baixa: {lancados}"],
                 f"em aberto {antes['open_amount']} -> {aberto} centavos, com um lançamento de {valor} no caixa")]

    # ---------- os limites ----------

    def avisos(self):
        empresa = self.empresas[0]
        entregas = f"notification.deliveries WHERE user_id = '{self.terceira}' AND template = 'member_added'"
        self.acrescenta(TERCEIRA, empresa)
        self.fila_vazia(60)
        primeiro = self.conta_linhas(entregas)
        self.copia_aviso("mais avisos", 5, self.terceira, empresa)
        self.fila_vazia(60)
        enviados = self.conta_linhas(entregas)
        tratados = self.conta_linhas(f"notification.inbox WHERE event_id IN ({self.copias('mais avisos', 5)})")
        textos = [texto for _, texto in self.registros_da_api()
                  if (achado := MENSAGEM.search(texto)) and achado.groups() == ("member_added", TERCEIRA)]
        com_a_frase = [k for k, texto in enumerate(textos, 1) if ULTIMO_AVISO in texto]
        certo = (enviados, tratados, len(textos), com_a_frase) == (5, 5, 5, [5])
        return [([] if primeiro == 1 else ["devia ser um"], f"{primeiro} aviso, por e-mail"),
                ([] if certo else ["não bate"], f"6 eventos: {enviados} avisos enviados, {len(textos)} no log, "
                                                f"{tratados + primeiro} tratados; a frase está no {com_a_frase}")]

    def registro_do_pedido(self):
        def pede(caminho):
            cabeca = self.com({"User-Agent": "n" * 600}, lambda: self.api("GET", caminho, inteiro=True))[1]
            return json.loads(self.espera(60, "o registro do pedido", lambda: self.sql(
                "SELECT jsonb_build_object('params', params, 'agente', user_agent)::text FROM audit.request_records "
                f"WHERE request_id = '{uuid.UUID(cabeca['x-request-id'])}'"), passo=0.5)[0][0])

        muitos = pede("/me?" + "&".join(f"p{n}=1" for n in range(60)))
        longo = pede("/me?texto=" + "a" * 2_000)["params"]["query"]["texto"]
        guardados, fora, agente = len(muitos["params"]["query"]), muitos["params"].get("left_out"), muitos["agente"]
        certo = (guardados, fora) == (50, 10) and agente == "n" * 511 + "…" and longo == "a" * 505 + "…"
        return [([] if certo else [f"navegador com {len(agente)}, valor com {len(longo)} e fim {longo[-1]!r}"],
                 f"60 parâmetros: {guardados} guardados e {fora} contados; textos cortados com …")]

    def trocas_de_contato(self):
        onde = ("auth.login_codes WHERE purpose = 'contact_change' AND created_at > now() - interval '24 hours'")
        self.semeia("contact_change", 99 - self.conta_linhas(onde), "1 hour")
        vieram = []
        try:
            for corpo in ({"email": "novo1@ensaio.invalid"}, {"email": "novo2@ensaio.invalid"},
                          {"phone": "(14) 97000-0001"}):
                codigo = self.com({"Cookie": self.sessao_membro, "X-Forwarded-For": "198.51.100.20"}, lambda: self.pede(
                    None, "POST", "/me/contact-changes", corpo))[0]
                self.fila_vazia(60)
                vieram.append((codigo, self.conta_linhas(onde)))
        finally:
            self.tira_sementes()
        return [([] if vieram == [(202, 100)] * 3 else ["devia parar em 100"],
                 f"(resposta, códigos em 24 horas) de três pedidos a partir de 99: {vieram}")]

    def codigos_da_conta(self, canal):
        """Uma conta nova: 1 quando o código dela sai, 0 quando não."""
        quem = self.conta_nova("198.51.100.30", canal)
        self.fila_vazia(60)
        return self.conta_linhas(f"auth.login_codes WHERE user_id = '{quem}' AND purpose = 'sign_up'")

    def contas_ate(self, limite, janela, idade, canais):
        onde = ("auth.login_codes WHERE purpose = 'sign_up' AND channel = 'email' "
                f"AND created_at > now() - interval '{janela}'")
        self.semeia("sign_up", limite - 1 - self.conta_linhas(onde), idade)
        try:
            return [self.codigos_da_conta(canal) for canal in canais]
        finally:
            self.tira_sementes()

    def contas_no_dia(self):
        vieram = self.contas_ate(300, "24 hours", "2 hours", ("email", "email"))
        return [([] if vieram == [1, 0] else ["devia ser [1, 0]"], f"códigos da 300ª e da 301ª conta: {vieram}")]

    def contas_na_hora(self):
        onde = "purpose = 'login' AND created_at > now() - interval '1 minute'"
        vieram = self.contas_ate(100, "1 hour", "10 minutes", ("email", "email", "whatsapp"))
        self.semeia("sign_up", 100, "10 minutes")
        try:
            segundos, _ = self.pede_codigo()
        finally:
            self.tira_sementes()
        entrada = self.conta_linhas(f"auth.login_codes WHERE user_id = '{self.pessoa}' AND {onde}")
        return [([] if (vieram, entrada) == ([1, 0, 1], 1) else ["devia ser [1, 0, 1], e 1 de entrada"],
                 f"códigos da 100ª e da 101ª conta por e-mail e da 1ª por WhatsApp: {vieram}; o de entrada saiu em "
                 f"{segundos:.1f} s")]

    def apagar_companhia(self):
        um, dois = self.empresas

        def pede(empresa):
            return self.com({"X-Forwarded-For": "198.51.100.40"}, lambda: self.pede(
                empresa, "POST", "/company/purge", {"channel": "email"}))

        def pedidos():
            return self.conta_linhas(f"party.company_purge_requests WHERE requested_by = '{self.pessoa}' "
                                     "AND created_at > now() - interval '24 hours'")

        def retrato():
            self.fila_vazia(90)
            return self.sql("SELECT (SELECT count(*) FROM party.company_purge_requests), (SELECT count(*) FROM "
                            "auth.login_codes WHERE purpose = 'company_purge'), (SELECT count(*) FROM "
                            "notification.deliveries WHERE template = 'company_purge_code'), "
                            "(SELECT count(*) FROM audit.change_records)")

        if (dos_dados := pedidos()) != 1:
            raise Parada(f"os dados inventados deixam 1 pedido nas 24 horas, e achei {dos_dados}")
        repetido = [pede(dois)[0], pede(dois)[0], pedidos()]
        cancelado = [self.pede(dois, "POST", "/company/purge/cancel")[0], pede(um)[0], pedidos()]
        self.fila_vazia(90)
        self.esquece_codigos()
        antes = retrato()
        codigo, corpo = pede(self.f)
        depois = retrato()
        repetido += [pede(um)[0], pedidos()]
        aceito = retrato()  # o que muda quando o pedido é aceito
        self.pede(um, "POST", "/company/purge/cancel")
        erro = (corpo or {}).get("error", {})
        certo = cancelado == [200, 202, 3] and (codigo, erro.get("code"), erro.get("message")) == (
            429, "company_purge_day_limit", PEDIDOS_DEMAIS)
        erros = [] if certo and antes == depois != aceito else [
            f"respostas {cancelado}; {erro.get('message')}; contagens {antes} -> {depois}, e com um pedido aceito "
            f"{aceito}"]
        return [(erros, f"o 4º responde {codigo} {erro.get('code')}, sem gravar nem enviar; o cancelado conta"),
                ([] if repetido == [202, 202, 2, 202, 3] else ["devia ser [202, 202, 2, 202, 3]"],
                 f"(respostas e pedidos contados) de novo na mesma companhia, antes e depois do limite: {repetido}")]

    def limites_da_nota(self):
        e = self.empresas[0]
        lote = self.api("POST", "/invoice-imports", empresa=e)["id"]
        lida, recusada = (201, "analysed", "signature_not_verified"), (201, "refused", "invalid_file")

        def le(mais):
            codigo, linha = self.manda_arquivo(e, f"/invoice-imports/{lote}/files", "file", self.outra_nota(mais))
            return codigo, linha.get("status"), linha.get("result_code")

        def muitas():
            tempos, vieram, fim = [], set(), time.time() + 5
            while len(tempos) < 10 or time.time() < fim:
                comeco = time.time()
                vieram.add(le(com_namespaces(5_000)))
                tempos.append(time.time() - comeco)
                time.sleep(0.2)
            return max(tempos), vieram, len(tempos)

        def par(dentro, fora):
            veio = [le(dentro), le(fora)]
            return [] if veio == [lida, recusada] else ["não bate"], f"dentro: {veio[0]}; acima: {veio[1]}"

        bytes_, namespaces = par(com_bytes(4_096), com_bytes(4_097)), par(com_namespaces(16), com_namespaces(17))
        (pior, vieram, notas), telas = self.com_gente_usando(muitas)
        erros, detalhe = self.responde(telas, 8)
        if vieram != {recusada} or pior >= 2:
            erros.append(f"as notas responderam {vieram}")
        codigo, corpo = self.manda_arquivo(e, "/invoices", "xml", self.outra_nota(com_namespaces(17)))
        erro = corpo.get("error", {})
        certo = (codigo, erro.get("code"), erro.get("field"), erro.get("message")) == (
            422, "invalid", "xml", XML_RECUSADO)
        return [bytes_, namespaces, (erros, f"{notas} notas, a mais lenta em {pior:.2f} s; telas: {detalhe}"),
                ([] if certo else ["não bate"], f"{codigo} {erro.get('code')} em {erro.get('field')}")]

    def contas_por_endereco(self):
        """A última etapa, com os ajustes de produção: as mensagens não têm para onde ir, e nada depende delas."""
        self.recria_api("producao", ENSAIO_AMBIENTE="production", S3_ENDPOINT="https://arquivos.ensaio.invalid",
                        DATABASE_MAX_CONNECTIONS="20")
        ajuste, casa, outra = self.ambiente_da_api()["APP_ENV"], "198.51.100.50", "198.51.100.51"
        vieram = [self.pede_conta(casa)[0] for _ in range(20)]
        time.sleep(61)  # o outro limite do endereço, de 20 pedidos por minuto
        vieram += [self.pede_conta(casa)[0] for _ in range(10)]
        codigo, corpo = self.pede_conta(casa)
        erro, de_fora = (corpo or {}).get("error", {}), self.pede_conta(outra)[0]
        certo = (ajuste, vieram, codigo, erro.get("code"), erro.get("message"), de_fora) == (
            "production", [201] * 30, 429, "too_many_requests", CONTAS_DEMAIS, 201)
        return [([] if certo else [f"respostas {dict(Counter(vieram))}; {erro.get('message')}"],
                 f"APP_ENV {ajuste}; {vieram.count(201)} contas criadas, a seguinte responde {codigo} "
                 f"{erro.get('code')}, e de outro endereço {de_fora}")]

    # ---------- o ensaio inteiro ----------

    def prova(self, etapa):
        for nomes, metodo in etapa:
            def passo():
                for nome, (erros, detalhe) in zip(nomes, getattr(self, metodo)(), strict=True):
                    self.anota(nome, not erros, "; ".join([*erros, detalhe]))

            comeco = time.time()
            self.tenta(nomes, passo)
            self.diz(f"TEMPO {metodo}: {time.time() - comeco:.0f} s")

    def deixa(self, etapa, contato, empresa):
        """O que a versão seguinte encontra na fila. Se não deu para deixar, é a prova dela que sai NÃO."""
        self.tenta(etapa[0][0], lambda: self.deixa_esperando(contato, empresa))

    def marca_os_dados(self):
        self.fila_vazia(120)
        self.dados_antes, linhas = self.foto_quieta(), self.linhas_por_tabela()
        vazias = [t for t in (*base.COM_DADOS, *r1.TOCADAS) if not self.dados_antes.get(t)]
        self.marca(self.item("dados criados na antiga"), not vazias,
                   f"sem nenhuma linha: {', '.join(vazias)}" if vazias else
                   f"{sum(linhas.values())} linhas em {sum(map(bool, linhas.values()))} de {len(linhas)} tabelas; "
                   f"totais {self.totais()}")

    def passa_para(self, passo, de, para):
        self.dados_antes, self.respostas_antes = self.foto_quieta(), self.respostas()
        migrations, linhas = self.aplicadas(), self.linhas_por_tabela()
        self.troca("a", passo, de, para)
        depois, agora = self.aplicadas(), self.linhas_por_tabela()
        self.anota(f"{passo}: nenhuma migration nova", depois == migrations, f"{len(migrations)} aplicadas antes, "
                   f"{len(depois)} depois, com a mesma hora")
        menos = [f"{t} {n} -> {agora.get(t)}" for t, n in linhas.items()
                 if t != "outbox.events" and agora.get(t, -1) < n]
        self.anota(f"{passo}: nenhuma tabela com menos linhas", not menos,
                   "; ".join(menos) or f"{len(linhas)} tabelas; {sum(linhas.values())} linhas antes, "
                   f"{sum(agora.values())} depois")
        codigo, _, corpo = self.http("api", "GET", "/health")
        self.anota(f"{passo}: /health responde ok", (codigo, json.loads(corpo)) == (200, {"data": {"status": "ok"}}),
                   f"{codigo} {corpo.decode(errors='replace')[:100]}")

    def ciclo(self):
        (ida, antiga, pequena), (volta, _, _), (de_novo, _, _) = self.passos
        self.abre_eventos()
        self.prepara_banco(antiga)
        self.sobe(antiga, "a-antiga")
        self.entra()
        self.cria_dados()
        self.liga_assistente()
        self.marca_os_dados()
        self.sonda = base.Sonda(self.portas)
        try:
            self.prova(NO_AR)
            self.passa_para(ida, antiga, pequena)
            self.prova(PEQUENA)
            self.deixa(VOLTA, SEGUNDA, self.empresas[0])
            self.passa_para(volta, pequena, antiga)
            self.prova(VOLTA)
            self.deixa(DE_NOVO, QUARTA, self.empresas[0])
            self.passa_para(de_novo, antiga, pequena)
            self.prova(DE_NOVO)
        finally:
            self.sonda.para()
        self.derruba()


# ---------- os dois modos ----------

def com_tempo(dono, *passos):
    for nome in passos:
        setattr(dono, nome, r7.cronometra(r7.com_lugar(getattr(dono, nome)), nome))


def limpa_logs(mont):
    """Os logs que vão no artefato, sem nada pessoal nem segredo."""
    for arquivo in (*mont.pasta.glob("logs/*"), *mont.pasta.glob("a/logs/*")) if mont.pasta else ():
        texto = arquivo.read_text(encoding="utf-8", errors="replace")
        for dono in (mont, *mont.estados):
            texto = dono.esconde(texto)
        arquivo.write_text(texto, encoding="utf-8")


def monta(servicos, versoes, pasta, saida):
    """Monta as imagens destas versões e as guarda num arquivo só."""
    mont = Montagem(argparse.Namespace(pasta=pasta, limite_min=60, porta=18080))
    mont.id = IMAGENS
    try:
        mont.prepara()
        mont.arvores = [mont.arvore(r7.resolve(versao)) for versao in versoes]
        mont.extrai()
        for arvore in mont.arvores:
            for servico in servicos:
                mont.monta(servico, arvore)
        mont.docker("save", "-o", saida, *mont.imagens, prazo=900)
    except Parada as erro:
        mont.diz(f"PAROU: {erro}")
        return 1
    mont.diz(f"{len(mont.imagens)} imagens em {Path(saida).stat().st_size / 1e6:.0f} MB")
    return 0


def ensaia(opcoes, resto):
    r1.ANTIGA, r1.NOVA = r7.resolve(opcoes.antiga), r7.resolve(opcoes.nova)
    print(f"no ar {r1.ANTIGA}\npequena {r1.NOVA}", flush=True)
    Montagem.de_onde = opcoes.imagens
    r1.Montagem, r1.Estado = Montagem, Estado
    com_tempo(Montagem, "prepara", "escolhe_versoes", "extrai", "confere_fontes", "constroi", "confere_imagens",
              "limpa")
    com_tempo(Estado, "prepara", "prepara_banco", "sobe", "entra", "cria_dados", "marca_os_dados", "troca", "ciclo",
              "limpa")
    sys.argv[1:] = resto
    comeco = time.time()
    codigo = r1.principal()
    itens = [(nome, certo) for mont in MONTAGENS for dono in (mont, *mont.estados)
             for nome, (certo, _) in dono.itens.items()]
    for nome, certo in itens:
        if certo is None:
            print(f"FAIL {next(NUMEROS)} {nome}: não chegou a rodar", flush=True)
    certas = sum(bool(certo) for _, certo in itens)
    for mont in MONTAGENS:
        limpa_logs(mont)
    print(f"{len(itens)} conferências: {certas} ok, {len(itens) - certas} FAIL; {(time.time() - comeco) / 60:.0f} min; "
          f"saída {codigo}", flush=True)
    return codigo


# ---------- autoteste: sem rede e sem Docker ----------

def vezes(comando, *erros):
    """Quantas vezes roda um comando que falha com estes erros, nesta ordem, e quantas ele avisa."""
    class Mudo:
        avisos = 0

        def nota(self, texto):
            self.avisos += 1

    def roda(self, comando, **resto):
        nonlocal rodou
        rodou += 1
        if rodou <= len(erros):
            raise Parada(f"docker build saiu com 1: {erros[rodou - 1]}")

    rodou, mudo = 0, Mudo()
    try:
        insiste(roda)(mudo, comando)
    except Parada:
        return rodou, mudo.avisos, "parou"
    return rodou, mudo.avisos, "seguiu"


def autoteste_da_rede():
    constroi, fora = ["docker", "build", "-t", "x"], "rust:1: unexpected status from HEAD request to x: 502 Bad Gateway"
    rust = "503 |     soma(a);\nerror: could not compile `finance` (lib) due to 1 previous error"
    r1.PARAR.set()  # para não esperar os 60 s
    assert vezes(constroi) == (1, 0, "seguiu")
    assert vezes(constroi, fora, "net/http: TLS handshake timeout") == (3, 2, "seguiu")
    assert vezes(constroi, *[fora] * 3) == (3, 2, "parou")
    assert vezes(["docker", "compose", "-p", "x", "up", "-d"], "429 Too Many Requests") == (2, 1, "seguiu")
    for erro in (rust, "#12 502.3 No space left on device", "src/a.rs:504:9: outro erro"):
        assert vezes(constroi, erro) == (1, 0, "parou"), erro
    assert vezes(["docker", "exec", "x", "psql"], "connection reset by peer") == (1, 0, "parou")
    r1.PARAR.clear()


def marcas(xml):
    """(bytes das marcas com namespace, namespaces declarados), contados sem o código do servidor."""
    com = [marca for marca in re.findall(rb"<([^<>?!/][^<>]*)>", xml) if b"xmlns" in marca]
    return sum(map(len, com)), sum(marca.count(b"xmlns") for marca in com)


def autoteste():
    import datetime as dt
    import email
    import xml.etree.ElementTree as arvore

    autoteste_da_rede()
    dia = dt.date(2027, 1, 1)
    assert cpf(529_982_247 - 700_000_000) == "52998224725" and len({cpf(n) for n in range(999)}) == 999
    chave = chave_da_nota(7, dia)
    assert len(chave) == 44 and chave[:6] == "412701" and chave[6:20] == EMITENTE
    assert marcas(nota_xml(1, dia, com_bytes(4_096))) == (4_096, 2)
    assert marcas(nota_xml(1, dia, com_bytes(4_097))) == (4_097, 2)
    assert [marcas(nota_xml(1, dia, com_namespaces(n)))[1] for n in (16, 17, 5_000)] == [16, 17, 5_000]
    assert marcas(nota_xml(1, dia, com_namespaces(17)))[0] < 4_096
    lida = arvore.fromstring(nota_xml(7, dia, com_namespaces(16)))
    assert lida.find(f"{{{NFE}}}infNFe").get("Id") == "NFe" + chave
    tipo, corpo = multiparte("file", "nota.xml", b"<a/>\r\n")
    parte, = email.message_from_bytes(f"Content-Type: {tipo}\r\n\r\n".encode() + corpo).get_payload()
    assert parte.get_param("name", header="Content-Disposition") == "file"
    assert parte.get_payload(decode=True) == b"<a/>\r\n"

    log = registros(
        "2026-12-31T12:00:00.5Z \x1b[2m2026-12-31T12:00:00.400000Z\x1b[0m \x1b[32m INFO\x1b[0m \x1b[1mjob\x1b[0m"
        "\x1b[1m{\x1b[0m\x1b[3mjob\x1b[0m\x1b[2m=\x1b[0m\"ticket_stock\" \x1b[3mrequest_id\x1b[0m\x1b[2m=\x1b[0m01"
        "\x1b[1m}\x1b[0m\x1b[2m:\x1b[0m \x1b[2mapp::jobs\x1b[0m\x1b[2m:\x1b[0m job finished \x1b[3mcount\x1b[0m"
        "\x1b[2m=\x1b[0m0\n"
        "2026-12-31T12:00:01Z 2026-12-31T12:00:01.000000Z  INFO notification::log: development message, not sent "
        "channel=email template=member_added destination=a@ensaio.invalid subject=\"Aviso\" body=Primeira linha.\n"
        "2026-12-31T12:00:01Z \n"
        f"2026-12-31T12:00:01Z {ULTIMO_AVISO}\n"
        "2026-12-31T12:00:02Z 2026-12-31T12:00:02.000000Z  WARN app::jobs: job will be tried again job=\"x\"\n")
    assert len(log) == 3 and TRABALHO.search(log[0][1])[1] == "ticket_stock" and log[1][0] - log[0][0] == 0.5
    assert MENSAGEM.search(log[1][1]).groups() == ("member_added", "a@ensaio.invalid") and ULTIMO_AVISO in log[1][1]
    assert [bool(SEM_CONEXAO.search(texto)) for _, texto in log] == [False, False, True]
    assert Estado.responde([(0.1, 200, "/me")] * 20)[0] == []
    assert len(Estado.responde([(6, 200, "/me"), (0.1, 503, "/me")])[0]) == 3

    provas = [prova for etapa in (NO_AR, PEQUENA, VOLTA, DE_NOVO) for prova in etapa]
    nomes = [nome for quais, _ in provas for nome in quais]
    assert len(set(nomes)) == len(nomes) and all(callable(getattr(Estado, metodo, None)) for _, metodo in provas)
    print(f"autoteste: certo; {len(nomes)} conferências próprias e "
          f"{3 * (len(base.CONFERENCIAS) + len(DE_CADA_TROCA))} das trocas", flush=True)


def principal():
    leitor = argparse.ArgumentParser(description="Ensaio curto da versão pequena (só na nuvem)", allow_abbrev=False)
    leitor.add_argument("--autoteste", action="store_true")
    leitor.add_argument("--monta", nargs="+", choices=base.SERVICOS)
    leitor.add_argument("--versoes", nargs="+")
    leitor.add_argument("--saida")
    leitor.add_argument("--antiga")
    leitor.add_argument("--nova")
    leitor.add_argument("--imagens")
    opcoes, resto = leitor.parse_known_args()
    if opcoes.autoteste:
        autoteste()
        return 0
    r1.Comum.roda = insiste(r1.Comum.roda)
    if opcoes.monta:
        pasta = argparse.ArgumentParser()
        pasta.add_argument("--pasta", required=True)
        return monta(opcoes.monta, opcoes.versoes, pasta.parse_args(resto).pasta, opcoes.saida)
    if not (opcoes.antiga and opcoes.nova and opcoes.imagens):
        leitor.error("informe --antiga, --nova e --imagens, ou --monta, ou --autoteste")
    return ensaia(opcoes, resto)


if __name__ == "__main__":
    sys.exit(principal())
