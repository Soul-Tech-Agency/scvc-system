#!/usr/bin/env python3
"""Ensaio de publicacao com o compose de producao. SO NA NUVEM, so com dados inventados.

Na raiz do repositorio:
  python3 ensaio_publicacao.py --antiga A --nova N --pasta PASTA_NOVA [--volta V --ida I]
Cada versao e um commit ou uma arvore que ja exista no repositorio. Ver LEIA.md.
"""
import argparse
import atexit
import base64
import datetime as dt
import hashlib
import hmac
import ipaddress
import json
import mmap
import os
import re
import secrets
import shlex
import shutil
import signal
import socket
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid
from pathlib import Path

ESTADOS = ("desligado", "ligado")
SERVICOS = ("api", "mcp", "web")
CONFERENCIAS = (
    "sobe e fica saudável",
    "api, web e mcp trocam juntas",
    "a anterior parou antes de a seguinte migrar",
    "tempo fora do ar medido",
    "migrations do banco são as da versão",
    "dados da antiga iguais, por consulta",
    "dados da antiga iguais, pela API",
    "grava depois da troca, e o gravado antes continua",
    "assistente continua como estava, nas duas companhias",
    "segue saudável e respondendo no fim da troca",
)
# Sem uma linha em cada uma destas, "dados iguais" nao provaria nada.
COM_DADOS = (
    "finance.sales", "finance.settlements", "finance.account_period_closes", "finance.month_closes",
    "inventory.movements", "inventory.movement_lines", "inventory.stock_balances",
    "weighing.tickets", "weighing.manual_tickets", "weighing.ticket_stock", "party.companies",
)
SITE = "https://app.ensaio.invalid"
API_PUBLICA = "https://api.ensaio.invalid"
MCP_PUBLICO = "https://mcp.ensaio.invalid/mcp"
CLIENTE = "https://claude.ai/oauth/mcp-oauth-client-metadata"
RETORNO = "https://claude.ai/api/mcp/auth_callback"
SEP = "\x1f"
MIGRATION = re.compile(r"^backend/(?:app|crates/([^/]+))/migrations/(\d+)_[^/]*\.up\.sql$")


class Parada(Exception):
    """O primeiro resultado inesperado: o ensaio para aqui."""


def agora():
    return time.time()


def hora(instante):
    if instante is None:
        return "não apareceu"
    return dt.datetime.fromtimestamp(instante, dt.timezone.utc).strftime("%H:%M:%S.%f")[:-3] + "Z"


class Ensaio:
    def __init__(self, opcoes):
        self.id = "kim-pub-" + secrets.token_hex(4)
        self.opcoes = opcoes
        self.segredos = []
        self.itens = {}
        self.notas = []
        self.inicio = agora()
        self.processos = []
        self.seguidos = {}
        self.imagens = []
        self.no_ar = None
        self.sonda = None
        self.pasta = None
        self.limpo = False

    # ---------- relatorio ----------

    def planeja(self, nome):
        self.itens[nome] = (None, "não chegou a rodar")

    def marca(self, nome, certo, detalhe=""):
        if nome not in self.itens:
            raise Parada(f"item fora do plano: {nome}")
        self.itens[nome] = (bool(certo), self.esconde(detalhe))
        self.diz(f"{'SIM' if certo else 'NÃO'}  {nome}{': ' + detalhe if detalhe else ''}")
        self.escreve()
        if not certo:
            raise Parada(f"{nome}: {detalhe}")

    def nota(self, texto):
        self.notas.append(self.esconde(texto))
        self.diz("      " + texto)
        self.escreve()

    def diz(self, texto):
        print(f"{dt.datetime.now().strftime('%H:%M:%S')} {self.esconde(texto)}", flush=True)

    def esconde(self, texto):
        for segredo in self.segredos:
            texto = texto.replace(segredo, "***")
        return texto

    def tudo_certo(self):
        return bool(self.itens) and all(certo for certo, _ in self.itens.values())

    def escreve(self, fim=None):
        if self.pasta is None:
            return
        linhas = ["# Ensaio de publicação", "", f"- Ensaio: {self.id}"]
        linhas += [f"- {nome}: árvore `{arvore}`" for nome, arvore in getattr(self, "versoes", {}).items()]
        linhas += [f"- Duração até aqui: {(agora() - self.inicio) / 60:.0f} min"]
        if fim:
            linhas += [f"- **{self.esconde(fim)}**"]
        linhas += ["", "| Item | Resultado | Detalhe |", "|---|---|---|"]
        for nome, (certo, detalhe) in self.itens.items():
            detalhe = detalhe.replace("|", "/").replace("\n", " ")
            linhas.append(f"| {nome} | {'SIM' if certo else 'NÃO'} | {detalhe} |")
        linhas += ["", "## Tempos e avisos", ""] + [f"- {nota}" for nota in self.notas]
        (self.pasta / "relatorio.md").write_text("\n".join(linhas) + "\n", encoding="utf-8")

    # ---------- comandos ----------

    def roda(self, comando, entrada=None, prazo=600, ambiente=None, aceita_erro=False, registro=None):
        nome = " ".join(str(parte) for parte in comando[:4])
        if not self.limpo:
            resta = self.inicio + self.opcoes.limite_min * 60 - agora()
            if resta <= 0:
                raise Parada(f"passou do limite total de {self.opcoes.limite_min} min (--limite-min)")
            prazo = min(prazo, resta)
        try:
            feito = subprocess.run(
                [str(parte) for parte in comando],
                input=entrada.encode() if isinstance(entrada, str) else entrada,
                stdin=subprocess.DEVNULL if entrada is None else None,
                capture_output=True,
                timeout=prazo,
                env=ambiente,
            )
        except FileNotFoundError:
            raise Parada(f"falta o programa {comando[0]}")
        except subprocess.TimeoutExpired:
            raise Parada(f"passou de {prazo:.0f} s: {nome}")
        saida = feito.stdout.decode(errors="replace")
        erro = feito.stderr.decode(errors="replace")
        if registro:
            (self.pasta / "logs" / registro).write_text(self.esconde(saida + erro), encoding="utf-8")
        if feito.returncode != 0 and not aceita_erro:
            onde = f" (tudo em logs/{registro})" if registro else ""
            raise Parada(f"{nome} saiu com {feito.returncode}{onde}: {(erro or saida).strip()[-1200:]}")
        return saida if not aceita_erro else (feito.returncode, saida, erro)

    def git(self, *partes):
        return self.roda(["git", "-C", self.repo, *partes])

    def docker(self, *partes, **resto):
        return self.roda(["docker", *partes], **resto)

    def compose(self, arvore, *partes, **resto):
        # Ambiente minimo: uma variavel do shell venceria a do arquivo.
        ambiente = {
            nome: os.environ[nome]
            for nome in ("PATH", "HOME", "DOCKER_CONFIG", "DOCKER_CONTEXT", "DOCKER_HOST")
            if nome in os.environ
        }
        ambiente.update(
            TMPDIR=str(self.pasta / "tmp"), COMPOSE_PROFILES="rustfs", ENSAIO_VERSAO=arvore[:12]
        )
        return self.roda(
            [
                "docker", "compose", "-p", self.id, "--env-file", self.pasta / "env",
                "-f", self.fonte(arvore) / "deploy" / "docker-compose.yml",
                "-f", self.pasta / "override.yml", *partes,
            ],
            ambiente=ambiente, **resto,
        )

    def fonte(self, arvore):
        return self.pasta / "src" / arvore[:12]

    def imagem(self, servico, arvore):
        return f"{self.id}-{servico}:{arvore[:12]}"

    # ---------- preparo ----------

    def prepara(self):
        if sys.platform != "linux":
            raise Parada("este ensaio só roda na nuvem (Linux)")
        for programa in ("git", "docker", "tar"):
            if shutil.which(programa) is None:
                raise Parada(f"falta o programa {programa}")
        self.repo = Path(self.roda(["git", "rev-parse", "--show-toplevel"]).strip()).resolve()
        pasta = Path(self.opcoes.pasta).resolve()
        if pasta == self.repo or self.repo in pasta.parents:
            raise Parada("a pasta de trabalho não pode ficar dentro do repositório")
        if pasta.exists():
            raise Parada(f"a pasta {pasta} já existe: use uma nova")
        pasta.mkdir(mode=0o700, parents=True)
        self.pasta = pasta
        for nome in ("tmp", "src", "logs", "conteudo", "buildx"):
            (pasta / nome).mkdir()
        os.environ["TMPDIR"] = str(pasta / "tmp")
        os.environ["BUILDX_CONFIG"] = str(pasta / "buildx")

        destino = os.environ.get("DOCKER_HOST") or self.docker(
            "context", "inspect", "--format", "{{.Endpoints.docker.Host}}"
        ).strip()
        if not destino.startswith("unix://"):
            raise Parada("o Docker aponta para outra máquina: o ensaio só usa o Docker desta")
        self.diz(f"Docker {self.docker('version', '--format', '{{.Server.Version}}').strip()}, "
                 f"compose {self.docker('compose', 'version', '--short').strip()}")

        self.portas = {nome: self.opcoes.porta + n for n, nome in enumerate(SERVICOS)}
        for nome, porta in self.portas.items():
            with socket.socket() as teste:
                teste.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
                try:
                    teste.bind(("127.0.0.1", porta))
                except OSError:
                    raise Parada(f"a porta {porta} ({nome}) já está em uso: escolha outra com --porta")
        self.raiz_docker = self.docker("info", "-f", "{{.DockerRootDir}}").strip()

    def exige_disco(self, minimo):
        try:
            livre = min(shutil.disk_usage(onde).free for onde in (self.raiz_docker, self.pasta)) / 1e9
        except OSError as erro:
            raise Parada(f"não deu para medir o disco do Docker: {erro}")
        if livre < minimo:
            raise Parada(f"só {livre:.0f} GB livres, e preciso de {minimo} GB")
        return livre

    def arvore(self, texto):
        codigo, saida, _ = self.roda(
            ["git", "-C", self.repo, "rev-parse", "--verify", "--quiet", "--end-of-options",
             texto + "^{tree}"], aceita_erro=True)
        if codigo != 0:
            raise Parada(f"não achei a versão {texto} no repositório (as da 2b nascem com arvores-2b.sh)")
        return saida.strip()

    def migrations(self, arvore):
        achadas = {}
        for linha in self.git("ls-tree", "-r", arvore).splitlines():
            dados, caminho = linha.split("\t", 1)
            nome = MIGRATION.match(caminho)
            if nome:
                achadas[(nome[1] or "app", int(nome[2]))] = (dados.split()[2], caminho)
        if not achadas:
            raise Parada(f"a árvore {arvore[:12]} não tem migrations: não é uma versão do sistema")
        return achadas

    def escolhe_versoes(self):
        o = self.opcoes
        antiga, nova = self.arvore(o.antiga), self.arvore(o.nova)
        if antiga == nova:
            raise Parada("a antiga e a nova são a mesma árvore")
        self.migs = {antiga: self.migrations(antiga), nova: self.migrations(nova)}

        def acrescenta(de, para, quem):
            perdidas = [f"{m} {v}" for (m, v), (blob, _) in self.migs[de].items()
                        if self.migs[para].get((m, v), ("",))[0] != blob]
            if perdidas:
                raise Parada(f"{quem}: migrations que sumiram ou mudaram: {', '.join(perdidas[:5])}. "
                             "O banco já as tem, e a api não subiria")
            return [chave for chave in self.migs[para] if chave not in self.migs[de]]

        novas = acrescenta(antiga, nova, "da antiga para a nova")
        if novas and not o.volta:
            raise Parada(
                f"a nova traz {len(novas)} migration(s): " + ", ".join(f"{m} {v}" for m, v in novas[:5])
                + ". Pelo guia (docs/deploy/easypanel.md, \"Voltar para uma versão anterior\"), não se volta "
                "só o código: a api antiga não inicia. Informe em --volta a versão de volta já preparada, "
                "que leva essas migrations")
        volta = self.arvore(o.volta) if o.volta else antiga
        self.migs.setdefault(volta, self.migrations(volta))
        da_volta = acrescenta(nova, volta, "da nova para a volta")
        if da_volta and not o.ida:
            raise Parada("a volta traz migration própria: informe em --ida a versão nova que também a leva")
        ida = self.arvore(o.ida) if o.ida else nova
        self.migs.setdefault(ida, self.migrations(ida))
        acrescenta(volta, ida, "da volta para a ida de novo")

        self.versoes = {"antiga": antiga, "nova": nova, "volta": volta, "ida de novo": ida}
        self.arvores = list(dict.fromkeys(self.versoes.values()))
        livre = self.exige_disco(5 + 10 * len(self.arvores))
        self.nota(f"disco livre no começo: {livre:.0f} GB")
        self.passos = [("ida", antiga, nova), ("volta", nova, volta), ("ida de novo", volta, ida)]
        self.nota(f"migrations novas na ida: {len(novas)}; na volta: {len(da_volta)}")
        for nome, de, para in (("volta", antiga, volta), ("ida de novo", nova, ida)):
            fora = [c for c in self.git("diff", "--name-only", de, para).splitlines()
                    if "/migrations/" not in c]
            if fora:
                self.nota(f"a versão \"{nome}\" difere em {len(fora)} arquivo(s) além das migrations, "
                          f"como {fora[0]}")
        self.nota("conferir à mão: o registro de entrega da nova (docs/delivery/log/) não pode dizer "
                  "\"só para a frente\"")

        for arvore in self.arvores:
            self.planeja(f"imagens da {arvore[:12]} com o conteúdo certo")
        self.planeja("imagens diferentes entre as versões")
        for estado in ESTADOS:
            self.planeja(f"[{estado}] dados criados na antiga")
            for passo, _, _ in self.passos:
                for conferencia in CONFERENCIAS:
                    self.planeja(f"[{estado}] {passo}: {conferencia}")
        self.planeja("limpeza só do que o ensaio criou")
        self.escreve()

    def extrai(self):
        # O Docker compara tamanho e data, e nao o conteudo: cada versao tem a sua data, ou ele reusa o arquivo da outra.
        for ordem, arvore in enumerate(self.arvores, 1):
            pacote = self.pasta / "tmp" / "fonte.tar"
            self.git("archive", "--format=tar", "-o", str(pacote), arvore, "backend", "frontend", "deploy")
            self.fonte(arvore).mkdir()
            self.roda(["tar", "-xf", pacote, "-C", self.fonte(arvore)])
            pacote.unlink()
            data = int(time.time()) - 3600 * ordem
            for arquivo in self.fonte(arvore).rglob("*"):
                os.utime(arquivo, (data, data), follow_symlinks=False)

    def inventa_ambiente(self):
        def b64(n):
            return base64.b64encode(secrets.token_bytes(n)).decode()

        chave, senha = secrets.token_hex(16), secrets.token_hex(32)
        secretos = {
            "POSTGRES_PASSWORD": secrets.token_hex(24),
            "BACKUP_POSTGRES_PASSWORD": secrets.token_hex(24),
            "AUTH_CODE_SECRET": b64(48),
            "CERTIFICATE_KEY": b64(32),
            "MCP_INTROSPECTION_SECRET": b64(48),
            "BACKUP_ENCRYPTION_PASSPHRASE": b64(48),
            "BACKUP_FILES_ENCRYPTION_PASSPHRASE": b64(48),
            "RUSTFS_ACCESS_KEY": chave,
            "RUSTFS_SECRET_KEY": senha,
            "S3_ACCESS_KEY_ID": chave,
            "S3_SECRET_ACCESS_KEY": senha,
            "BACKUP_S3_ACCESS_KEY_ID": chave,
            "BACKUP_S3_SECRET_ACCESS_KEY": senha,
            "SMTP_PASSWORD": secrets.token_hex(16),
            "EVOLUTION_INSTANCE_TOKEN": secrets.token_hex(16),
        }
        self.segredos = sorted(set(secretos.values()), key=len, reverse=True)
        self.chave_dos_codigos = base64.b64decode(secretos["AUTH_CODE_SECRET"])
        # Enderecos .invalid nunca resolvem: nenhum e-mail, WhatsApp ou arquivo sai daqui.
        publicos = {
            "WEB_PUBLIC_URL": SITE,
            "API_PUBLIC_URL": API_PUBLICA,
            "MCP_PUBLIC_URL": MCP_PUBLICO,
            "ASSISTANT_MULTI_COMPANY": "true",
            "SMTP_HOST": "correio.ensaio.invalid",
            "SMTP_FROM": "nao-responda@ensaio.invalid",
            "EVOLUTION_API_URL": "https://whatsapp.ensaio.invalid",
            "EVOLUTION_INSTANCE": "ensaio",
            "S3_ENDPOINT": "https://arquivos.ensaio.invalid",
            "S3_REGION": "us-east-1",
            "S3_BUCKET": "ensaio-arquivos",
            "BACKUP_S3_ENDPOINT": "http://rustfs:9000",
            "BACKUP_S3_BUCKET": "ensaio-copias",
        }
        arquivo = self.pasta / "env"
        with os.fdopen(os.open(arquivo, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as saida:
            for nome, valor in {**secretos, **publicos}.items():
                saida.write(f"{nome}={valor}\n")

        dentro = {"api": 8080, "mcp": 8081, "web": 3000}
        linhas = ["services:"]
        for servico in SERVICOS:
            linhas += [f"  {servico}:", f"    image: {self.id}-{servico}:${{ENSAIO_VERSAO:?}}", "    ports:",
                       f"      - \"127.0.0.1:{self.portas[servico]}:{dentro[servico]}\""]
        for servico in ("postgres", "rustfs", "backup", "backup-files"):
            linhas += [f"  {servico}:", f"    container_name: {self.id}-{servico}"]
        (self.pasta / "override.yml").write_text("\n".join(linhas) + "\n")

    def confere_compose(self):
        usadas = []
        redes = self.docker("network", "ls", "-q").split()
        for rede in json.loads(self.docker("network", "inspect", *redes)) if redes else []:
            for faixa in (rede.get("IPAM") or {}).get("Config") or []:
                if faixa.get("Subnet"):
                    usadas.append((rede["Name"], ipaddress.ip_network(faixa["Subnet"], strict=False)))
        for arvore in self.arvores:
            pronto = json.loads(self.compose(arvore, "config", "--format", "json"))
            for nome, servico in pronto["services"].items():
                fixo = servico.get("container_name")
                if fixo and not fixo.startswith(self.id):
                    raise Parada(f"o serviço {nome} da {arvore[:12]} usa o nome fixo {fixo}: poderia ser de "
                                 "outro projeto. Acrescentar ao override")
                for porta in servico.get("ports") or []:
                    if porta.get("host_ip") != "127.0.0.1" or nome not in SERVICOS:
                        raise Parada(f"o serviço {nome} da {arvore[:12]} publicaria uma porta para fora")
                for volume in servico.get("volumes") or []:
                    if volume.get("type") == "bind":
                        raise Parada(f"o serviço {nome} da {arvore[:12]} monta uma pasta desta máquina")
            for grupo in ("volumes", "networks"):
                for nome, item in (pronto.get(grupo) or {}).items():
                    item = item or {}
                    if item.get("external") or not item.get("name", self.id).startswith(self.id):
                        raise Parada(f"{grupo} {nome} da {arvore[:12]} não é só deste ensaio")
                    for faixa in (item.get("ipam") or {}).get("config") or []:
                        rede = ipaddress.ip_network(faixa["subnet"])
                        for dona, usada in usadas:
                            if usada.version == rede.version and usada.overlaps(rede):
                                raise Parada(f"a rede {dona}, que já existe aqui, usa a faixa {rede} do "
                                             "compose. Não apago o que não criei")

    # ---------- imagens ----------

    def constroi(self):
        extras = shlex.split(os.environ.get("CONSTRUIR_COM", ""))
        for arvore in self.arvores:
            curta, fonte = arvore[:12], self.fonte(arvore)
            for servico in SERVICOS:
                self.exige_disco(10)
                comeco = agora()
                comando = ["build", *extras, "--progress", "plain", "--label", f"ensaio.arvore={arvore}",
                           # Uma cache por versao: na mesma, o cargo da por pronto o programa da outra.
                           "--build-arg", f"BUILDKIT_CACHE_MOUNT_NS=kim-ensaio-{curta}",
                           "-t", self.imagem(servico, arvore)]
                if servico == "web":
                    comando += ["--build-arg", f"NEXT_PUBLIC_API_URL={API_PUBLICA}",
                                "--build-arg", "NEXT_PUBLIC_MEDIA_URL=", fonte / "frontend"]
                else:
                    comando += ["--target", servico, fonte / "backend"]
                self.diz(f"montando {servico} da {curta} (logs/montar-{servico}-{curta}.txt)")
                self.imagens.append(self.imagem(servico, arvore))
                self.docker(*comando, prazo=7200, registro=f"montar-{servico}-{curta}.txt")
                self.diz(f"{servico} da {curta} pronta em {(agora() - comeco) / 60:.1f} min")

    def id_da_imagem(self, servico, arvore):
        return self.docker("image", "inspect", "-f", "{{.Id}}", self.imagem(servico, arvore)).strip()

    def tira_da_imagem(self, servico, arvore, caminho):
        destino = self.pasta / "conteudo" / f"{servico}-{arvore[:12]}"
        copia = f"{self.id}-copia"
        self.docker("create", "--name", copia, self.imagem(servico, arvore))
        try:
            self.docker("cp", f"{copia}:{caminho}", destino)
        finally:
            self.docker("rm", "-f", copia, aceita_erro=True)
        return destino

    def textos(self, arvore, servico):
        """(tudo que a versao escreve, so as linhas de codigo, os textos que marcam a versao)."""
        # Procura-se a marca na versao inteira, com testes: assim ela nunca e um texto que as duas tem.
        raiz, dentro, fins, padrao = {
            "api": ("backend", ("backend/app/src", "backend/crates"), (".rs",), r'"([^"\\\n{}]{24,})"'),
            "mcp": ("backend", ("backend/mcp/src",), (".rs",), r'"([^"\\\n{}]{24,})"'),
            "web": ("frontend/src", ("frontend/src",), (".ts", ".tsx"), r'"([ -!#-\[\]-~]{20,})"'),
        }[servico]
        tudo, codigo = [], []
        for arquivo in sorted((self.fonte(arvore) / raiz).rglob("*")):
            if not arquivo.is_file() or arquivo.suffix not in fins:
                continue
            nome = str(arquivo.relative_to(self.fonte(arvore)))
            texto = arquivo.read_text(encoding="utf-8", errors="replace")
            tudo.append(texto)
            if nome.startswith(dentro) and not ("test" in nome or "/fakes/" in nome or nome.endswith("/schema.ts")):
                codigo.append(re.split(r"#\[cfg\(test\)\]\nmod \w+ \{", texto)[0])
        linhas = (linha.strip() for linha in "\n".join(codigo).split("\n"))
        limpo = "\n".join(linha for linha in linhas if not linha.startswith(("//", "/*", "* ", "*/")))
        if not limpo:
            raise Parada(f"não achei o código de {servico} na {arvore[:12]}: as pastas mudaram de lugar")
        return "\n".join(tudo), limpo, set(re.findall(padrao, limpo))

    def confere_fontes(self):
        """Tudo que so depende do texto, em segundos, antes da primeira montagem."""
        self.blobs, self.fontes, self.proprios = {}, {}, {}
        for arvore in self.arvores:
            for alvo in ("AS api", "AS mcp"):
                if alvo not in (self.fonte(arvore) / "backend" / "Dockerfile").read_text(encoding="utf-8"):
                    raise Parada(f"o Dockerfile da {arvore[:12]} não tem o alvo {alvo[3:]}")
            for chave, (blob, caminho) in self.migs[arvore].items():
                self.blobs[blob] = ((self.fonte(arvore) / caminho).read_bytes(), chave)
            for servico in SERVICOS:
                self.fontes[servico, arvore] = self.textos(arvore, servico)
        for arvore in self.arvores:
            dela = {blob for blob, _ in self.migs[arvore].values()}
            for blob, (texto, chave) in self.blobs.items():
                if blob not in dela and any(texto in self.blobs[outro][0] for outro in dela):
                    raise Parada(f"a migration {chave[0]} {chave[1]} é parte de outra: não marca a versão")
        self.pares = [(a, b) for n, a in enumerate(self.arvores) for b in self.arvores[n + 1:]]
        for a, b in self.pares:
            for servico in SERVICOS:
                for esta, outra in ((a, b), (b, a)):
                    self.proprios[servico, esta, outra] = [
                        t for t in self.fontes[servico, esta][2] if t not in self.fontes[servico, outra][0]]
                quantos = [len(self.proprios[servico, x, y]) for x, y in ((a, b), (b, a))]
                if self.fontes[servico, a][1] != self.fontes[servico, b][1] and not any(quantos):
                    self.nota(f"{servico} {a[:7]}/{b[:7]}: o código muda sem texto próprio; só a soma do "
                              "programa mostra a diferença")

    def confere_imagens(self):
        conteudo, resumo = {}, {}
        for arvore in self.arvores:
            erros = []
            for servico in SERVICOS:
                rotulo = self.docker("image", "inspect", "-f", '{{index .Config.Labels "ensaio.arvore"}}',
                                     self.imagem(servico, arvore)).strip()
                if rotulo != arvore:
                    erros.append(f"{servico} com o rótulo de outra árvore")
            for servico, programa in (("api", "app"), ("mcp", "mcp")):
                arquivo = self.tira_da_imagem(servico, arvore, f"/usr/local/bin/{programa}")
                with open(arquivo, "rb") as aberto:
                    conteudo[servico, arvore] = mmap.mmap(aberto.fileno(), 0, access=mmap.ACCESS_READ)
                resumo[servico, arvore] = hashlib.sha256(conteudo[servico, arvore]).hexdigest()
            pasta = self.tira_da_imagem("web", arvore, "/app/.next")
            peças = {}
            for arquivo in sorted(pasta.rglob("*")):
                if arquivo.is_file() and arquivo.suffix in (".js", ".css"):
                    peças[str(arquivo.relative_to(pasta))] = arquivo.read_bytes()
            conteudo["web", arvore] = b"\0".join(peças.values())
            resumo["web", arvore] = hashlib.sha256(b"".join(sorted(
                hashlib.sha256(corpo).digest() for nome, corpo in peças.items()
                if nome.startswith("static/chunks/")))).hexdigest()
            if API_PUBLICA.encode() not in conteudo["web", arvore]:
                erros.append("web sem o endereço da api")
            proprias = {blob for blob, _ in self.migs[arvore].values()}
            for blob, (texto, chave) in self.blobs.items():
                if (conteudo["api", arvore].find(texto) >= 0) != (blob in proprias):
                    erros.append(f"api {'sem a' if blob in proprias else 'com a'} migration {chave[0]} {chave[1]}")
            self.marca(f"imagens da {arvore[:12]} com o conteúdo certo", not erros,
                       "; ".join(erros[:5]) or f"{len(proprias)} migrations dentro da api, nenhuma de outra versão")

        erros, detalhes = [], []
        for a, b in self.pares:
            for servico in SERVICOS:
                achou, sobrou, calada = 0, 0, False
                for esta, outra in ((a, b), (b, a)):
                    so_desta = self.proprios[servico, esta, outra]
                    achados = sum(conteudo[servico, esta].find(t.encode()) >= 0 for t in so_desta[:300])
                    sobrou += sum(conteudo[servico, outra].find(t.encode()) >= 0 for t in so_desta[:300])
                    achou += achados
                    calada = calada or bool(so_desta and not achados)
                iguais = resumo[servico, a] == resumo[servico, b]
                mesma_fonte = self.fontes[servico, a][1] == self.fontes[servico, b][1]
                mudou_migration = servico == "api" and {x for x, _ in self.migs[a].values()} != {
                    x for x, _ in self.migs[b].values()}
                par = f"{servico} {a[:7]}/{b[:7]}"
                if sobrou or (servico == "api" and calada):
                    erros.append(f"{par}: texto de uma versão na imagem da outra, ou fora da própria")
                elif iguais and (not mesma_fonte or mudou_migration):
                    erros.append(f"{par}: o código mudou e o programa saiu igual")
                elif iguais:
                    detalhes.append(f"{par} iguais, como o código delas")
                else:
                    detalhes.append(f"{par} diferentes ({achou} textos próprios achados)")
        self.marca("imagens diferentes entre as versões", not erros, "; ".join(erros or detalhes))
        for mapa in conteudo.values():
            if isinstance(mapa, mmap.mmap):
                mapa.close()
        shutil.rmtree(self.pasta / "conteudo")

    # ---------- banco ----------

    def sql(self, texto):
        saida = self.docker("exec", "-i", f"{self.id}-postgres", "psql", "-X", "-q", "-At", "-F", SEP,
                            "-v", "ON_ERROR_STOP=1", "-U", "scvc", "-d", "scvc", entrada=texto, prazo=120)
        return [linha.split(SEP) for linha in saida.split("\n") if linha]

    def aplicadas(self):
        esquemas = [linha[0] for linha in self.sql(
            "SELECT schemaname FROM pg_tables WHERE tablename = '_sqlx_migrations' ORDER BY 1")]
        if not esquemas:
            return {}
        uniao = " UNION ALL ".join(
            f"SELECT '{e}', version, success, extract(epoch FROM installed_on) FROM {e}._sqlx_migrations"
            for e in esquemas)
        return {(e, int(v)): (certo == "t", float(quando)) for e, v, certo, quando in self.sql(uniao)}

    def foto(self):
        """Todas as linhas de quatro areas, por chave primaria."""
        tabelas = self.sql("""
            SELECT n.nspname, c.relname, coalesce((
              SELECT string_agg(a.attname, ',' ORDER BY a.attnum)
              FROM pg_index i JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum = ANY (i.indkey)
              WHERE i.indrelid = c.oid AND i.indisprimary), '')
            FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
            WHERE c.relkind IN ('r', 'p') AND NOT c.relispartition
              AND n.nspname IN ('finance', 'inventory', 'weighing', 'party')
              AND c.relname NOT IN ('_sqlx_migrations', 'inbox')
            ORDER BY 1, 2""")
        chaves = {f"{esquema}.{tabela}": chave.split(",") if chave else None for esquema, tabela, chave in tabelas}
        linhas = self.sql(" UNION ALL ".join(
            f"SELECT '{t}', coalesce(jsonb_agg(to_jsonb(t)), '[]')::text FROM {t} t" for t in chaves))
        foto = {}
        for tabela, corpo in linhas:
            chave = chaves[tabela]
            foto[tabela] = {
                json.dumps([linha[c] for c in chave] if chave else linha, sort_keys=True): linha
                for linha in json.loads(corpo)}
        return foto

    def foto_quieta(self):
        """Espera as tarefas da subida e os eventos terminarem de gravar."""
        anterior = self.foto()
        for _ in range(18):
            time.sleep(10)
            atual = self.foto()
            if atual == anterior:
                return atual
            anterior = atual
        raise Parada("o banco não parou de mudar em 3 minutos: não dá para comparar")

    @staticmethod
    def perdas(antes, depois):
        erros = []
        for tabela, linhas in antes.items():
            if tabela not in depois:
                erros.append(f"{tabela} sumiu")
                continue
            for chave, linha in linhas.items():
                outra = depois[tabela].get(chave)
                if outra is None:
                    erros.append(f"{tabela} perdeu uma linha")
                    continue
                mudou = [c for c, valor in linha.items() if c not in outra or outra[c] != valor]
                if mudou:
                    erros.append(f"{tabela} mudou em {', '.join(mudou)}")
        return list(dict.fromkeys(erros))

    # ---------- http ----------

    class SemDesvio(urllib.request.HTTPRedirectHandler):
        def redirect_request(self, *_):
            return None

    abridor = urllib.request.build_opener(urllib.request.ProxyHandler({}), SemDesvio)

    def http(self, servico, metodo, caminho, corpo=None, cabecalhos=None, prazo=30):
        pedido = urllib.request.Request(
            f"http://127.0.0.1:{self.portas[servico]}{caminho}", data=corpo, headers=cabecalhos or {},
            method=metodo)
        try:
            with self.abridor.open(pedido, timeout=prazo) as resposta:
                return resposta.status, resposta.headers, resposta.read()
        except urllib.error.HTTPError as erro:
            return erro.code, erro.headers, erro.read()

    def api(self, metodo, caminho, corpo=None, empresa=None, aceita=(200, 201), inteiro=False):
        cabecalhos = {"Origin": SITE, "X-Forwarded-For": "203.0.113.7", "Content-Type": "application/json"}
        if getattr(self, "sessao", None):
            cabecalhos["Cookie"] = self.sessao
        if empresa:
            cabecalhos["X-Company-Id"] = empresa
        try:
            codigo, cabeca, texto = self.http(
                "api", metodo, caminho, None if corpo is None else json.dumps(corpo).encode(), cabecalhos)
        except OSError as erro:
            raise Parada(f"{metodo} {caminho} não respondeu: {erro}")
        if codigo not in aceita:
            raise Parada(f"{metodo} {caminho} respondeu {codigo}: {texto[:300].decode(errors='replace')}")
        if inteiro:
            return codigo, cabeca, json.loads(texto)
        return json.loads(texto)["data"]

    # ---------- dados ----------

    def entra(self):
        self.sessao = None
        pessoa = self.api("POST", "/users", {
            "name": "Pessoa do Ensaio", "document": "529.982.247-25", "email": "pessoa@ensaio.invalid",
            "phone": "(14) 99999-9999", "confirmation_channel": "email"})
        quem = str(uuid.UUID(pessoa["id"]))
        # Em producao o codigo nao vai para o log. O banco guarda o HMAC dele com o segredo deste ensaio.
        guardado = self.espera(60, "o código de entrada no banco", lambda: self.sql(
            f"SELECT code_hash FROM auth.login_codes WHERE user_id = '{quem}' ORDER BY created_at DESC LIMIT 1"))
        guardado = guardado[0][0]
        codigo = next((c for c in (f"{n:06d}" for n in range(1_000_000)) if hmac.new(
            self.chave_dos_codigos, c.encode(), hashlib.sha256).hexdigest() == guardado), None)
        if codigo is None:
            raise Parada("nenhum código de 6 dígitos bate com o guardado: a forma de guardar mudou")
        _, cabeca, _ = self.api("POST", "/auth/sessions", {"contact": "pessoa@ensaio.invalid", "code": codigo},
                                inteiro=True)
        self.sessao = cabeca["Set-Cookie"].split(";")[0]
        self.segredos.append(self.sessao.split("=", 1)[1])
        # A entrada so publica UserConfirmed; ate party trata-lo, criar companhia responde 403.
        self.espera(60, "a pessoa confirmada (evento UserConfirmed)", lambda: self.sql(
            f"SELECT 1 FROM party.users WHERE id = '{quem}' AND confirmed_at IS NOT NULL"))

    def espera(self, prazo, o_que, pergunta, passo=2):
        limite = agora() + prazo
        while True:
            resposta = pergunta()
            if resposta:
                return resposta
            if agora() > limite:
                raise Parada(f"não apareceu em {prazo} s: {o_que}")
            time.sleep(passo)

    def cria_dados(self):
        """Em cada companhia: contagem de estoque, venda com preco, ticket manual, baixa e mes fechado."""
        hoje = (dt.datetime.now(dt.timezone.utc) - dt.timedelta(hours=3)).date()
        primeiro = (hoje.replace(day=1) - dt.timedelta(days=1)).replace(day=1)
        mes, dia15 = primeiro.strftime("%Y-%m"), primeiro.replace(day=15).isoformat()
        self.empresas, self.caminhos, self.produto2, self.gravados = [], [], {}, []
        for nome, documento in (("Cerealista Ensaio Um", "11.222.333/0001-81"),
                                ("Cerealista Ensaio Dois", "11.444.777/0001-61")):
            e = self.api("POST", "/companies", {"name": nome, "document": documento, "kind": "grain_merchant"})["id"]
            self.empresas.append(e)

            def cria(caminho, corpo, metodo="POST"):
                return self.api(metodo, caminho, corpo, empresa=e)

            comprador = cria("/partners", {"name": "Comprador Ensaio", "types": ["customer"], "person_kind": "company"})["id"]
            fornecedor = cria("/partners", {"name": "Fornecedor Ensaio", "types": ["supplier"], "person_kind": "company"})["id"]
            safra = cria("/harvests", {
                "name": "Soja do ensaio", "crop": "soybean",
                "starts_on": (primeiro - dt.timedelta(days=60)).isoformat(),
                "ends_on": (primeiro + dt.timedelta(days=200)).isoformat()})["id"]
            soja = cria("/products", {"name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram"})["id"]
            outra = cria("/products", {"name": "Soja da contagem seguinte", "category": "grain",
                                       "subcategory": "soybean", "unit": "kilogram"})["id"]
            self.produto2[e] = (outra, safra)

            contagem = cria("/movements", {
                "kind": "adjustment", "direction": "increase", "reason": "Contagem de estoque",
                "lines": [{"product_id": soja, "harvest_id": safra, "quantity": 60_000_000}]})["id"]
            saida = cria("/movements", {
                "kind": "exit", "counterparty_id": comprador,
                "lines": [{"product_id": soja, "harvest_id": safra, "quantity": 6_000_000}]})["id"]
            venda = self.espera(90, "a venda da saída de estoque", lambda: self.api(
                "GET", f"/sales?movement_id={saida}", empresa=e))[0]["id"]
            cria(f"/sales/{venda}", {"price_per_sack": 13_000}, "PATCH")

            ticket = cria("/manual-tickets", {
                "direction": "inbound", "product_id": soja, "own_stock": True, "harvest_id": safra,
                "gross_weight_kg": 45_000, "tare_weight_kg": 15_000,
                "second_weighing_at": (dt.datetime.now(dt.timezone.utc) - dt.timedelta(minutes=2)).isoformat(),
                "tractor_plate": "ABC1D23", "reason": "paper_ticket"})["id"]
            self.espera(120, "o ticket no estoque", lambda: self.ticket_lancado(e, ticket))

            conta = cria("/accounts", {"name": "Caixa Ensaio", "kind": "cash", "opening_balance": 1_000_000,
                                       "opening_on": primeiro.isoformat()})["id"]
            categoria = cria("/categories", {"name": "Despesa Ensaio", "kind": "expense"})["id"]
            titulo = cria("/titles", {
                "kind": "payable", "partner_id": fornecedor, "category_id": categoria,
                "description": "Despesa do ensaio", "installments": [{"amount": 12_345, "due_on": dia15}]})["id"]
            versao = self.api("GET", f"/titles/{titulo}", empresa=e).get("version")
            baixa = cria("/settlements", {
                "title_id": titulo, "version": versao, "installment_number": 1, "account_id": conta,
                "amount": 12_345, "settled_on": dia15})["id"]
            cria(f"/accounts/{conta}/close-settings",
                 {"statement_mode": "without_statement", "first_close_month": mes, "version": 0}, "PATCH")
            cria(f"/accounts/{conta}/period-closes", {"month": mes, "counted_balance_cents": 987_655})
            estado = self.api("GET", f"/period-closes/months/{mes}", empresa=e)["state"]
            if estado != "closed":
                raise Parada(f"o mês {mes} ficou {estado}, e devia estar fechado")
            self.caminhos += [(e, c) for c in (
                f"/movements/{contagem}", f"/movements/{saida}", f"/tickets/{ticket}", f"/sales/{venda}", f"/titles/{titulo}",
                f"/settlements/{baixa}", f"/period-closes/months/{mes}", "/accounts",
                f"/stock-balances?product_id={soja}")]
        return mes

    def ticket_lancado(self, empresa, ticket):
        veio = self.api("GET", f"/tickets/{ticket}", empresa=empresa)
        if veio["stock_status"] not in ("requested", "posted"):
            raise Parada(f"o ticket não entrou no estoque: {veio['stock_status']} {veio.get('stock_rejection') or ''}")
        return veio["stock_status"] == "posted"

    def respostas(self):
        return {(e, c): self.api("GET", c, empresa=e) for e, c in self.caminhos}

    @classmethod
    def diferencas(cls, antes, depois, onde=""):
        """Campo novo pode; campo que sumiu ou mudou, nao."""
        if isinstance(antes, dict) and isinstance(depois, dict):
            erros = []
            for campo, valor in antes.items():
                if campo not in depois:
                    erros.append(f"{onde}.{campo} sumiu")
                else:
                    erros += cls.diferencas(valor, depois[campo], f"{onde}.{campo}")
            return erros
        if isinstance(antes, list) and isinstance(depois, list):
            if len(antes) != len(depois):
                return [f"{onde} tinha {len(antes)} e tem {len(depois)}"]
            return [erro for a, d in zip(antes, depois) for erro in cls.diferencas(a, d, onde + "[]")]
        return [] if antes == depois else [f"{onde} mudou"]

    def grava_mais(self, passo):
        for e in self.empresas:
            produto, safra = self.produto2[e]
            feito = self.api("POST", "/movements", {
                "kind": "adjustment", "direction": "increase", "reason": f"Contagem depois da {passo}",
                "lines": [{"product_id": produto, "harvest_id": safra, "quantity": 1_000_000}]}, empresa=e)
            self.gravados.append((e, feito["id"], feito["reason"], feito["lines"][0]["quantity"]))

    def confere_gravados(self):
        erros = []
        for e, movimento, motivo, quantidade in self.gravados:
            veio = self.api("GET", f"/movements/{movimento}", empresa=e)
            if (veio["reason"], veio["lines"][0]["quantity"]) != (motivo, quantidade):
                erros.append(f"{motivo} mudou")
        return erros

    # ---------- assistente ----------

    def consente(self, aceita):
        """O pedido nasce por SQL: a rota de verdade buscaria um arquivo em claude.ai."""
        prova = secrets.token_urlsafe(48)
        desafio = base64.urlsafe_b64encode(hashlib.sha256(prova.encode()).digest()).decode().rstrip("=")
        pedido = str(uuid.uuid4())
        self.sql(f"""
            INSERT INTO auth.assistant_authorizations
              (id, client_id, client_name, redirect_uri, state, code_challenge, scopes, resource,
               created_at, expires_at)
            VALUES ('{pedido}', '{CLIENTE}', 'Claude', '{RETORNO}', 'ensaio', '{desafio}',
                    ARRAY['read', 'full'], '{MCP_PUBLICO}', now(), now() + interval '10 minutes')""")
        codigo, _, corpo = self.api("POST", f"/auth/assistant/authorizations/{pedido}/consent",
                                    {"companies": [{"company_id": e, "scope": "read"} for e in self.empresas]},
                                    aceita=aceita, inteiro=True)
        return codigo, corpo, prova

    def liga_assistente(self):
        for e in self.empresas:
            self.api("PUT", "/company/assistant", {"enabled": True}, empresa=e)
        _, corpo, prova = self.consente((200,))
        volta = urllib.parse.parse_qs(urllib.parse.urlsplit(corpo["data"]["redirect_to"]).query)
        codigo, _, texto = self.http("api", "POST", "/oauth/token", urllib.parse.urlencode({
            "grant_type": "authorization_code", "code": volta["code"][0], "redirect_uri": RETORNO,
            "client_id": CLIENTE, "code_verifier": prova, "resource": MCP_PUBLICO}).encode(),
            {"Content-Type": "application/x-www-form-urlencoded", "X-Forwarded-For": "203.0.113.7"})
        if codigo != 200:
            raise Parada(f"o assistente não recebeu a chave: {codigo}")
        chaves = json.loads(texto)
        self.acesso = chaves["access_token"]
        self.segredos += [self.acesso, chaves["refresh_token"]]
        erros = self.assistente_errado("ligado")
        if erros:
            raise Parada("o assistente não ligou na antiga: " + "; ".join(erros))

    def pergunta_ao_mcp(self):
        try:
            codigo, _, texto = self.http("mcp", "POST", "/mcp", json.dumps({
                "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": "list_companies", "arguments": {}}}).encode(), {
                "Host": urllib.parse.urlsplit(MCP_PUBLICO).hostname, "Authorization": f"Bearer {self.acesso}",
                "Content-Type": "application/json", "Accept": "application/json, text/event-stream",
                "MCP-Protocol-Version": "2025-06-18"})
        except OSError as erro:
            return 0, str(erro)
        return codigo, texto.decode(errors="replace")

    def assistente_errado(self, estado, acabou_de_desligar=False):
        ligado, erros = estado == "ligado", []
        for n, e in enumerate(self.empresas, 1):
            if self.api("GET", "/company", empresa=e)["assistant_enabled"] is not ligado:
                erros.append(f"companhia {n}: o botão mudou")
        codigo, texto = self.pergunta_ao_mcp()
        # So o evento CompanyAssistantDisabled tira a conexao: ate la, e so ate la, um 200 e esperado.
        for _ in range(12 if acabou_de_desligar else 0):
            if codigo != 200:
                break
            time.sleep(5)
            codigo, texto = self.pergunta_ao_mcp()
        if not (codigo == 200 and all(e in texto for e in self.empresas) if ligado else codigo == 401):
            erros.append(f"o mcp respondeu {codigo}, esperado {200 if ligado else 401}")
        if not ligado:
            codigo, corpo, _ = self.consente((200, 409))
            if codigo != 409 or "assistant_disabled" not in json.dumps(corpo):
                erros.append("uma conexão nova foi aceita com o assistente desligado")
        return erros

    # ---------- troca ----------

    def conteiner(self, servico):
        ids = self.docker("ps", "-aq", "--no-trunc", "--filter", f"label=com.docker.compose.project={self.id}",
                          "--filter", f"label=com.docker.compose.service={servico}",
                          "--filter", "label=com.docker.compose.oneoff=False").split()
        if len(ids) != 1:
            raise Parada(f"esperava um contêiner de {servico}, achei {len(ids)}")
        return ids[0]

    def segue_log(self, rotulo, servico, conteiner):
        if conteiner in self.seguidos:
            return
        caminho = self.pasta / "logs" / f"{rotulo}-{servico}-{conteiner[:12]}.txt"
        with open(caminho, "wb") as saida:
            self.processos.append(subprocess.Popen(
                ["docker", "logs", "-f", "-t", conteiner], stdin=subprocess.DEVNULL, stdout=saida,
                stderr=subprocess.STDOUT))
        self.seguidos[conteiner] = caminho

    def no_log(self, conteiner, frase):
        """Hora da ultima linha com a frase, pela marca do proprio Docker."""
        achada = None
        for linha in self.seguidos[conteiner].read_text(errors="replace").splitlines():
            limpa = re.sub(r"\x1b\[[0-9;]*m", "", linha)
            if frase in limpa:
                achada = self.instante(limpa.split(" ", 1)[0]) or achada
        return achada

    @staticmethod
    def instante(texto):
        partes = re.match(r"^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)(\.\d+)?Z$", texto)
        if not partes:
            return None
        inteiro = dt.datetime.strptime(partes[1], "%Y-%m-%dT%H:%M:%S").replace(tzinfo=dt.timezone.utc)
        return inteiro.timestamp() + float(partes[2] or 0)

    def abre_eventos(self):
        caminho = self.pasta / "logs" / "eventos.jsonl"
        with open(caminho, "wb") as saida:
            self.processos.append(subprocess.Popen(
                ["docker", "events", "--filter", "type=container", "--filter",
                 f"label=com.docker.compose.project={self.id}", "--format", "{{json .}}"],
                stdin=subprocess.DEVNULL, stdout=saida, stderr=subprocess.DEVNULL))
        self.arquivo_eventos = caminho
        time.sleep(2)

    def evento(self, conteiner, acao, desde):
        """Ultimo evento do conteiner desde o comeco da troca: (hora, codigo de saida)."""
        achado = (None, None)
        for linha in self.arquivo_eventos.read_text(errors="replace").splitlines():
            try:
                evento = json.loads(linha)
            except json.JSONDecodeError:
                continue
            quando = evento.get("timeNano", 0) / 1e9
            if evento.get("Action") == acao and evento["Actor"]["ID"] == conteiner and quando >= desde:
                achado = (quando, evento["Actor"]["Attributes"].get("exitCode"))
        return achado

    def saudaveis(self, prazo=300):
        limite = agora() + prazo
        while True:
            estados = {s: self.docker("inspect", "-f", "{{.State.Status}} {{.State.Health.Status}} {{.RestartCount}}",
                                      self.conteiner(s)).strip() for s in SERVICOS}
            if all(estado == "running healthy 0" for estado in estados.values()):
                return
            if agora() > limite:
                raise Parada(f"não ficaram saudáveis em {prazo} s: {estados}")
            time.sleep(2)

    def sobe(self, arvore, rotulo):
        self.no_ar = arvore
        self.compose(arvore, "up", "-d", "--no-build", prazo=1200, registro=f"{rotulo}-up.txt")
        self.saudaveis()
        for servico in SERVICOS:
            self.segue_log(rotulo, servico, self.conteiner(servico))

    def prepara_banco(self, arvore):
        self.no_ar = arvore
        self.compose(arvore, "up", "-d", "--no-build", "--wait", "postgres", "rustfs", prazo=600)
        for balde in ("ensaio-arquivos", "ensaio-copias"):
            self.compose(arvore, "run", "--rm", "-T", "rustfs-setup", "mkdir", f"local:{balde}", prazo=300)

    def troca(self, estado, passo, de, para):
        def item(numero):
            return f"[{estado}] {passo}: {CONFERENCIAS[numero]}"

        rotulo = f"{estado}-{passo.replace(' ', '-')}"
        velhos = {s: self.conteiner(s) for s in SERVICOS}
        antes = self.aplicadas()
        self.sonda.exige_no_ar()
        comeco = agora()
        self.diz(f"[{estado}] {passo}: {de[:12]} -> {para[:12]}")
        try:
            self.sobe(para, rotulo)
            time.sleep(10)
            self.saudaveis(30)
        except Parada as erro:
            self.marca(item(0), False, str(erro))
        novos = {s: self.conteiner(s) for s in SERVICOS}
        self.marca(item(0), True, "api, mcp e web saudáveis, sem reinício")

        erradas = [s for s in SERVICOS if novos[s] == velhos[s] or self.docker(
            "inspect", "-f", "{{.Image}}", novos[s]).strip() != self.id_da_imagem(s, para)]
        self.marca(item(1), not erradas, f"ficou da outra versão: {', '.join(erradas)}" if erradas
                   else f"as três em {para[:12]}")

        paradas = {s: self.evento(velhos[s], "die", comeco) for s in SERVICOS}
        porteiro = self.conteiner("backup-gate")
        copia_comeco, _ = self.evento(porteiro, "start", comeco)
        copia_fim, copia_saida = self.evento(porteiro, "die", comeco)
        nova_comeco, _ = self.evento(novos["api"], "start", comeco)
        depois = self.aplicadas()
        migradas = sorted(quando for chave, (_, quando) in depois.items() if chave not in antes)
        atende = self.no_log(novos["api"], "listening")
        horas = [paradas["api"][0], copia_comeco, copia_fim, nova_comeco, *migradas[:1], *migradas[-1:], atende]
        self.nota(f"[{estado}] {passo}, horas: " + "; ".join(
            [f"{s} anterior parou {hora(paradas[s][0])}" for s in SERVICOS]
            + [f"log da api anterior \"stopped gracefully\" {hora(self.no_log(velhos['api'], 'stopped gracefully'))}",
               f"cópia de segurança {hora(copia_comeco)} a {hora(copia_fim)}",
               f"api seguinte iniciou {hora(nova_comeco)}",
               f"migrations {hora(migradas[0])} a {hora(migradas[-1])}" if migradas else "nenhuma migration nova",
               f"api seguinte atende {hora(atende)}"]))
        erros = []
        if None in horas or any(quando is None for quando, _ in paradas.values()):
            erros.append("faltou uma das horas")
        else:
            if horas != sorted(horas):
                erros.append("as horas estão fora da ordem")
            if max(quando for quando, _ in paradas.values()) >= nova_comeco:
                erros.append("algo da versão anterior ainda rodava quando a seguinte iniciou")
        if copia_saida != "0":
            erros.append(f"a cópia de segurança saiu com {copia_saida}")
        if paradas["api"][1] != "0":
            erros.append(f"a api anterior saiu com {paradas['api'][1]}, e não por vontade própria")
        self.marca(item(2), not erros, "; ".join(erros) or
                   f"a api anterior parou {nova_comeco - paradas['api'][0]:.1f} s antes de a seguinte iniciar")

        fora = {s: self.sonda.fora_do_ar(s, comeco) for s in SERVICOS}
        self.marca(item(3), None not in fora.values(), ", ".join(
            f"{s} {'não medido ou não voltou' if t is None else f'{t:.0f} s'}" for s, t in fora.items()))

        no_codigo = sorted(versao for _, versao in self.migs[para])
        no_banco = sorted(versao for _, versao in depois)
        falhas = [chave for chave, (certo, _) in depois.items() if not certo]
        self.marca(item(4), no_codigo == no_banco and not falhas,
                   f"{len(no_banco)} no banco, {len(no_codigo)} no código, {len(migradas)} aplicadas agora")

        erros = self.perdas(self.dados_antes, self.foto_quieta())
        self.marca(item(5), not erros, "; ".join(erros[:6]) or
                   f"{sum(len(l) for l in self.dados_antes.values())} linhas de "
                   f"{sum(bool(l) for l in self.dados_antes.values())} tabelas; vazias não contam")
        agora_diz, erros = self.respostas(), []
        for (e, caminho), resposta in self.respostas_antes.items():
            erros += self.diferencas(resposta, agora_diz[e, caminho], caminho.split("?")[0])
        self.marca(item(6), not erros, "; ".join(erros[:6]) or f"{len(self.respostas_antes)} respostas")

        erros = self.confere_gravados()
        self.grava_mais(passo)
        erros += self.confere_gravados()
        self.marca(item(7), not erros, "; ".join(erros) or f"{len(self.gravados)} contagens novas até aqui")

        erros = self.assistente_errado(estado)
        self.marca(item(8), not erros, "; ".join(erros) or estado)

        for servico in SERVICOS:
            texto = self.seguidos[novos[servico]].read_text(errors="replace")
            quantos = len(re.findall(r"\bERROR\b|panicked", re.sub(r"\x1b\[[0-9;]*m", "", texto)))
            if quantos:
                self.nota(f"[{estado}] {passo}: {quantos} linha(s) de erro no log de {servico}, para ler "
                          f"(logs/{self.seguidos[novos[servico]].name}); e-mail e arquivos falham de propósito")
        try:
            self.saudaveis(30)
            self.sonda.exige_no_ar()
        except Parada as erro:
            self.marca(item(9), False, str(erro))
        self.marca(item(9), True, "sem reinício")

    def ciclo(self, estado):
        antiga = self.versoes["antiga"]
        self.prepara_banco(antiga)
        self.sobe(antiga, f"{estado}-antiga")
        self.entra()
        mes = self.cria_dados()
        self.liga_assistente()
        if estado == "desligado":
            for e in self.empresas:
                self.api("PUT", "/company/assistant", {"enabled": False}, empresa=e)
            erros = self.assistente_errado(estado, acabou_de_desligar=True)
            if erros:
                raise Parada("o assistente não desligou na antiga: " + "; ".join(erros))
        self.dados_antes = self.foto_quieta()
        vazias = [tabela for tabela in COM_DADOS if not self.dados_antes.get(tabela)]
        if vazias:
            raise Parada(f"sem nenhuma linha na antiga: {', '.join(vazias)}")
        sem_linhas = [tabela for tabela, linhas in self.dados_antes.items() if not linhas]
        self.nota(f"[{estado}] {len(sem_linhas)} tabelas vazias na antiga, não provadas; as da balança: "
                  + ", ".join(tabela for tabela in sem_linhas if tabela.startswith("weighing.")))
        self.respostas_antes = self.respostas()
        self.marca(f"[{estado}] dados criados na antiga", True,
                   f"nas duas companhias: contagem, venda, ticket, baixa e mês {mes} fechado; assistente {estado}")
        self.sonda = Sonda(self.portas)
        try:
            time.sleep(6)
            for passo, de, para in self.passos:
                self.troca(estado, passo, de, para)
        finally:
            self.sonda.para()
        self.derruba()

    # ---------- limpeza ----------

    def derruba(self):
        if self.no_ar:
            self.compose(self.no_ar, "down", "-v", "--remove-orphans", prazo=300)
            self.no_ar = None

    def limpa(self):
        """So o projeto, as imagens e os arquivos com o nome deste ensaio."""
        if self.limpo or self.pasta is None:
            return
        self.limpo = True
        erros = []
        if self.sonda:
            self.sonda.para()
        if self.no_ar and not all(certo for nome, (certo, _) in self.itens.items() if not nome.startswith("limpeza")):
            for partes, registro in ((("ps", "-a"), "falha-estado.txt"),
                                     (("logs", "--no-color", "-t"), "falha-todos.txt")):
                try:
                    self.compose(self.no_ar, *partes, aceita_erro=True, prazo=120, registro=registro)
                except Parada as erro:
                    self.nota(f"não guardei {registro}: {erro}")
        try:
            self.derruba()
        except Parada as erro:
            erros.append(str(erro)[:300])
        for processo in self.processos:
            processo.terminate()
        self.docker("rm", "-f", f"{self.id}-copia", aceita_erro=True)
        for imagem in self.imagens:
            self.docker("image", "rm", imagem, aceita_erro=True)
        dono = f"label=com.docker.compose.project={self.id}"
        for tipo, comando in (("contêiner", ("ps", "-aq", "--filter", dono)),
                              ("volume", ("volume", "ls", "-q", "--filter", dono)),
                              ("rede", ("network", "ls", "-q", "--filter", dono)),
                              ("imagem", ("image", "ls", "-q", "--filter", f"reference={self.id}-*"))):
            codigo, saida, _ = self.docker(*comando, aceita_erro=True)
            if codigo != 0 or saida.strip():
                erros.append(f"sobrou {tipo}: {' '.join(saida.split()) or 'não deu para conferir'}")
        for nome in ("env", "override.yml"):
            (self.pasta / nome).unlink(missing_ok=True)
        for nome in ("src", "tmp", "conteudo", "buildx"):
            shutil.rmtree(self.pasta / nome, ignore_errors=True)
        if "limpeza só do que o ensaio criou" in self.itens:
            self.marca("limpeza só do que o ensaio criou", not erros,
                       "; ".join(erros) or "ficam o relatório, os logs e a cache de montagem do Docker")
        elif erros:
            raise Parada("; ".join(erros))


class Sonda:
    """Pergunta de fora, uma vez por segundo, se cada servico responde."""

    CAMINHOS = {"api": "/health", "mcp": "/.well-known/oauth-protected-resource", "web": "/"}

    def __init__(self, portas):
        self.fim = threading.Event()
        self.amostras = {servico: [] for servico in SERVICOS}
        self.linhas = [threading.Thread(target=self.mede, args=(s, portas[s]), daemon=True) for s in SERVICOS]
        for linha in self.linhas:
            linha.start()

    def mede(self, servico, porta):
        cabecalhos = {"Host": urllib.parse.urlsplit(MCP_PUBLICO).hostname} if servico == "mcp" else {}
        pedido = urllib.request.Request(f"http://127.0.0.1:{porta}{self.CAMINHOS[servico]}", headers=cabecalhos)
        while not self.fim.is_set():
            comeco = agora()
            try:
                with Ensaio.abridor.open(pedido, timeout=0.9) as resposta:
                    certo = resposta.status < 400
            except urllib.error.HTTPError as erro:
                certo = erro.code < 400
            except Exception:
                certo = False
            self.amostras[servico].append((comeco, certo))
            self.fim.wait(max(0.0, 1 - (agora() - comeco)))

    def exige_no_ar(self):
        for servico, amostras in self.amostras.items():
            if len(amostras) < 3 or agora() - amostras[-1][0] > 3 or not all(certo for _, certo in amostras[-3:]):
                raise Parada(f"{servico} não está respondendo")

    def fora_do_ar(self, servico, desde):
        """Da ultima resposta boa antes da falha ate a primeira boa depois dela.

        None se nao voltou, se faltou medida, ou se nenhuma falha foi vista: as tres sao recriadas.
        """
        amostras = list(self.amostras[servico])
        falhas = [quando for quando, certo in amostras if not certo and quando >= desde]
        horas = [desde, *(quando for quando, _ in amostras if quando >= desde), agora()]
        if not falhas or any(depois - antes > 3 for antes, depois in zip(horas, horas[1:])):
            return None
        antes = [quando for quando, certo in amostras if certo and quando < falhas[0]]
        depois = [quando for quando, certo in amostras if certo and quando > falhas[-1]]
        return depois[0] - antes[-1] if antes and depois else None

    def para(self):
        self.fim.set()
        for linha in self.linhas:
            linha.join(timeout=5)


def principal():
    leitor = argparse.ArgumentParser(description="Ensaio de publicação com o compose de produção (só na nuvem)")
    leitor.add_argument("--antiga", required=True, help="commit ou árvore no ar")
    leitor.add_argument("--nova", required=True, help="commit ou árvore que vai subir")
    leitor.add_argument("--pasta", required=True, help="pasta de trabalho, que ainda não existe")
    leitor.add_argument("--volta", help="versão de volta preparada; obrigatória se a nova traz migration")
    leitor.add_argument("--ida", help="a nova outra vez; obrigatória se a volta traz migration própria")
    leitor.add_argument("--limite-min", type=int, default=240, help="teto do ensaio inteiro, em minutos")
    leitor.add_argument("--porta", type=int, default=18080, help="primeira de três portas livres")
    ensaio = Ensaio(leitor.parse_args())

    def interrompe(numero, _):
        raise Parada(f"interrompido pelo sinal {numero}")

    for sinal in (signal.SIGTERM, signal.SIGHUP, signal.SIGINT):
        signal.signal(sinal, interrompe)
    atexit.register(ensaio.limpa)

    fim = None
    try:
        ensaio.prepara()
        ensaio.escolhe_versoes()
        ensaio.extrai()
        ensaio.confere_fontes()
        ensaio.inventa_ambiente()
        ensaio.confere_compose()
        ensaio.constroi()
        ensaio.confere_imagens()
        ensaio.abre_eventos()
        for estado in ESTADOS:
            ensaio.ciclo(estado)
    except Parada as erro:
        fim = f"PAROU: {erro}"
    except Exception as erro:
        fim = f"PAROU por um defeito do próprio script: {type(erro).__name__}: {erro}"
    for sinal in (signal.SIGTERM, signal.SIGHUP, signal.SIGINT):
        signal.signal(sinal, signal.SIG_IGN)
    try:
        ensaio.limpa()
    except Exception as erro:
        fim = fim or f"PAROU na limpeza: {erro}"
    certo = fim is None and ensaio.tudo_certo()
    fim = fim or ("TUDO SIM" if certo else "HÁ ITENS COM NÃO")
    ensaio.escreve(fim)
    ensaio.diz(fim)
    if ensaio.pasta:
        ensaio.diz(f"relatório: {ensaio.pasta / 'relatorio.md'}")
    return 0 if certo else 1


if __name__ == "__main__":
    sys.exit(principal())
