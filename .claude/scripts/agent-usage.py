import json, glob, os, sys, collections, re
P = os.path.expanduser('~/.claude/projects/-Users-luanviniciusdias-www-marco-management')
exclude = sys.argv[1:]
rows = []
for f in glob.glob(f'{P}/*/subagents/*.jsonl'):
    if any(e in f for e in exclude): continue
    meta = f[:-6] + '.meta.json'
    t = json.load(open(meta)).get('agentType', '?') if os.path.exists(meta) else '?'
    seen = set(); calls = 0; tin = 0; out = 0; peak = 0; doc_chars = 0; pending = {}
    for line in open(f):
        try: d = json.loads(line)
        except: continue
        m = d.get('message') or {}
        if d.get('type') == 'assistant' and m.get('usage') and m.get('id') not in seen:
            seen.add(m.get('id')); u = m['usage']; calls += 1
            ctx = u.get('input_tokens',0)+u.get('cache_creation_input_tokens',0)+u.get('cache_read_input_tokens',0)
            tin += ctx; out += u.get('output_tokens',0); peak = max(peak, ctx)
        if d.get('type') == 'assistant':
            for c in m.get('content') or []:
                if isinstance(c, dict) and c.get('type') == 'tool_use' and c.get('name') == 'Read':
                    p = c['input'].get('file_path','')
                    if p.endswith('CLAUDE.md') or 'design-system' in p or '/design/system/' in p or '/docs/' in p: pending[c['id']] = p
        if d.get('type') == 'user':
            for c in m.get('content') if isinstance(m.get('content'), list) else []:
                if isinstance(c, dict) and c.get('type') == 'tool_result' and c.get('tool_use_id') in pending:
                    cc = c.get('content'); s = cc if isinstance(cc, str) else json.dumps(cc)
                    doc_chars += len(s)
    rows.append((t, calls, tin, out, peak, doc_chars // 4))
agg = collections.defaultdict(lambda: [0]*7)
for t, calls, tin, out, peak, doc in rows:
    a = agg[t]; a[0]+=1; a[1]+=calls; a[2]+=tin; a[3]+=out; a[4]+=peak; a[5]+=doc
print(f"{'agent':16}{'runs':>5}{'turns/run':>10}{'ctx-in M':>10}{'out k':>8}{'avg peak k':>11}{'docs read k/run':>16}")
for t, a in sorted(agg.items(), key=lambda x: -x[1][2]):
    n = a[0]; print(f"{t:16}{n:5}{a[1]/n:10.0f}{a[2]/1e6:10.1f}{a[3]/1e3:8.0f}{a[4]/n/1e3:11.0f}{a[5]/n/1e3:16.1f}")
tot = [sum(a[i] for a in agg.values()) for i in range(6)]
print(f"{'TOTAL':16}{tot[0]:5}{'':10}{tot[2]/1e6:10.1f}{tot[3]/1e3:8.0f}")
