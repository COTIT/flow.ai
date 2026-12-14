#!/usr/bin/env bash
# Tests for assistant-agent.sh against a fake ElevenLabs on 127.0.0.1; no live calls, fake keys only.
#   bash deploy/assistant-agent-publish.test.sh
set -Eeuo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
tmp="$(mktemp -d)"
server=""
trap '[[ -z "$server" ]] || kill "$server" 2> /dev/null || true; rm -rf "$tmp"' EXIT
fail() { echo "FAIL: $*" >&2; [[ ! -f "$tmp/out" ]] || sed 's/^/  | /' "$tmp/out" >&2; exit 1; }

KEY=xi_fake_KEY0123456789
AGENT=agent_FAKEDEV000000001
printf 'OTHER=1\nELEVENLABS_API_KEY=%s\nELEVENLABS_AGENT_ID=%s\n' "$KEY" "$AGENT" > "$tmp/env.local"
printf '%s\n' "$KEY" > "$tmp/raw_key"

# Fake provider: one agent and its client tools, state in files, every request logged.
cat > "$tmp/fake.py" <<'PY'
import json, os, pathlib, sys
from http.server import BaseHTTPRequestHandler, HTTPServer
state = pathlib.Path(sys.argv[1]); key = sys.argv[2]
def load(name): return json.loads((state / name).read_text())
def save(name, value): (state / name).write_text(json.dumps(value))
def merge(into, patch):
    for k, v in patch.items():
        if isinstance(v, dict) and isinstance(into.get(k), dict): merge(into[k], v)
        else: into[k] = v
class H(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def reply(self, code, body):
        raw = json.dumps(body).encode(); self.send_response(code)
        self.send_header('Content-Type', 'application/json'); self.send_header('Content-Length', str(len(raw)))
        self.end_headers(); self.wfile.write(raw)
    def handle_any(self, method):
        body = None
        if method in ('PATCH', 'POST'):
            body = json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        with open(state / 'log', 'a') as log:
            log.write(json.dumps({'method': method, 'path': self.path, 'body': body}) + '\n')
        if self.headers.get('xi-api-key') != key: return self.reply(401, {'detail': 'bad key'})
        parts = self.path.strip('/').split('/')
        mode = (state / 'mode').read_text().strip() if (state / 'mode').exists() else ''
        if self.path.startswith('/v1/convai/knowledge-base?'):
            docs = [load(p.name) for p in sorted(state.glob('doc_*.json'))]
            rows = [{k: d[k] for k in ('id','type','name')} for d in docs]
            if 'cursor=more' in self.path:
                return self.reply(200, {'documents':rows[10:], 'has_more':False})
            return self.reply(200, {'documents':rows[:10], 'has_more':len(rows)>10, 'next_cursor':'more'})
        if parts[:3] == ['v1', 'convai', 'knowledge-base']:
            if method == 'POST' and parts[3:] == ['text']:
                doc_id = 'doc_PRIVATE%03d' % len(list(state.glob('doc_*.json')))
                save(doc_id+'.json', dict(body, id=doc_id, type='text', indexes=[]))
                return self.reply(200, {'id':doc_id,'name':body['name']})
            d=load(parts[3]+'.json')
            if method=='GET' and parts[4]=='content':
                return self.reply(200, 'tampered' if mode=='tamper' else d['text'])
            if parts[4]=='rag-index':
                if method=='POST':
                    d['indexes']=[{'model':body['model'],'status':'failed' if mode=='fail_index' else 'succeeded'}]
                    save(parts[3]+'.json',d)
                    return self.reply(200, {'model':body['model'],'status':'in_progress'})
                return self.reply(200, {'indexes':d['indexes']})
        if method == 'GET' and parts == ['v1', 'workspace', 'webhooks']:
            return self.reply(200, load('webhooks.json'))
        if parts[:3] == ['v1', 'convai', 'agents'] and len(parts) == 4:
            agent = load('agent.json')
            if method == 'PATCH':
                if mode != 'ignore_patch': merge(agent, body)
                if mode == 'drop_webhook': agent['platform_settings']['workspace_overrides']['webhooks']['send_audio'] = True
                if mode == 'drop_voice': agent['conversation_config'].pop('tts', None)
                n = int((state / 'n').read_text()) + 1 if (state / 'n').exists() else 1
                (state / 'n').write_text(str(n)); agent['version_id'] = 'agtvrsn_new%04d' % n
                save('agent.json', agent)
            return self.reply(200, agent)
        if method == 'POST' and parts == ['v1', 'convai', 'tools']:
            n = len(list(state.glob('tool_tool_CREATED*.json'))) + 1
            tid = 'tool_CREATED%011d' % n
            save('tool_%s.json' % tid, {'id': tid, 'tool_config': body['tool_config']})
            save('deps_%s.json' % tid, {'agents': [{'type': 'available', 'id': load('agent.json')['agent_id'], 'name': load('agent.json')['name']}], 'has_more': False})
            return self.reply(200, {'id': tid})
        if parts[:3] == ['v1', 'convai', 'tools'] and len(parts) == 5 and parts[4] == 'dependent-agents':
            return self.reply(200, load('deps_%s.json' % parts[3]))
        if parts[:3] == ['v1', 'convai', 'tools'] and len(parts) == 4:
            if not (state / ('tool_%s.json' % parts[3])).exists(): return self.reply(404, {})
            tool = load('tool_%s.json' % parts[3])
            if method == 'PATCH':
                tool['tool_config'] = body['tool_config']; save('tool_%s.json' % parts[3], tool)
            return self.reply(200, tool)
        self.reply(404, {})
    def do_GET(self): self.handle_any('GET')
    def do_PATCH(self): self.handle_any('PATCH')
    def do_POST(self): self.handle_any('POST')
srv = HTTPServer(('127.0.0.1', 0), H)
(state / 'port').write_text(str(srv.server_port))
srv.serve_forever()
PY

# fixture <shared:0|1> [missing tool]: live agent = template with older values plus environment-only fields;
# every template tool is attached, except the one named (a new tool the publish must create).
fixture() {
  rm -rf "$tmp/state" && mkdir -p "$tmp/state"
  # Start as if only Development were live on this template, whatever the real record says today.
  python3 - "$HERE/assistant-validation.json" "$tmp/validation.json" <<'PY'
import json, sys
ev = json.load(open(sys.argv[1]))
ev['provider']['templateSha256'] = '0' * 64
for env in ('staging', 'production'):
    ev['provider'].get('applied', {}).pop(env, None)
open(sys.argv[2], 'w').write(json.dumps(ev, indent=2, ensure_ascii=False) + '\n')
PY
  cp "$tmp/validation.json" "$tmp/validation.start.json"
  python3 - "$HERE" "$tmp/state" "$AGENT" "$1" "${2:-}" <<'PY'
import copy, json, pathlib, sys
here, state, agent_id, shared, missing = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2]), sys.argv[3], sys.argv[4] == '1', sys.argv[5]
IDS = {'discover_genesy_tools': 'tool_DISCOVERFAKE0001', 'execute_genesy_tool': 'tool_EXECUTEFAKE00001', 'open_flow_view': 'tool_OPENVIEWFAKE0001', 'open_conversation_report': 'tool_REPORTFAKE000001', 'ask_flow_questions': 'tool_QUESTIONFAKE0001'}
t = json.loads((here / 'assistant-agent.template.json').read_text())
live = copy.deepcopy(t['configuration'])
cc = live['conversation_config']
cc['conversation']['max_duration_seconds'] = 600
cc['turn']['silence_end_call_timeout'] = 60
cc['agent']['prompt']['knowledge_base'] = [{'type':'text','id':'doc_UNRELATED','name':'Other document','usage_mode':'prompt'}]
cc['agent']['prompt']['rag'] = {'enabled':False, 'max_documents_length':12345, 'optional_rag_enabled':False, 'knowledge_base_tool_info':{'enabled_strategies':['keyword']}}
cc['agent']['prompt']['prompt'] = 'Old prompt.\nSecond line.'
cc['agent']['prompt']['tool_ids'] = [IDS[t['name']] for t in t['clientTools'] if t['name'] != missing]
cc['tts'] = {'voice_id': 'voice_FAKEVOICE000001', 'stability': 0.5}
cc['language_presets']['nl']['first_message_translation'] = {'source_hash': 'x'}
ps = live['platform_settings']
ps['auth']['require_origin_header'] = True
ps['auth']['allowlist'] = [{'hostname': 'office.fake-origin.test'}]
ps['call_limits'] = {'daily_limit': 150}
live.update({'agent_id': agent_id, 'name': 'Sayla Development', 'version_id': 'agtvrsn_old0001'})
(state / 'agent.json').write_text(json.dumps(live))
(state / 'webhooks.json').write_text(json.dumps({'webhooks': [{'webhook_id': 'hook_FAKESTAGING0001', 'webhook_url': 'https://staging-office.genesy.app/api/voice/history-webhook', 'auth_type': 'hmac', 'is_disabled': False, 'is_auto_disabled': False}, {'webhook_id': 'hook_FAKEPRODUCTION01', 'webhook_url': 'https://office.genesy.app/api/voice/history-webhook', 'auth_type': 'hmac', 'is_disabled': False, 'is_auto_disabled': False}]}))
tools = {tool['name']: copy.deepcopy(tool) for tool in t['clientTools']}
tools['execute_genesy_tool'].update({'force_pre_tool_speech': True, 'pre_tool_speech': 'force'})
tools['execute_genesy_tool']['extra_server_field'] = 'kept'
for name, tid in IDS.items():
    if name == missing or name not in tools: continue
    (state / ('tool_%s.json' % tid)).write_text(json.dumps({'id': tid, 'tool_config': tools[name]}))
    agents = [{'type': 'available', 'id': agent_id, 'name': 'Sayla Development'}]
    if shared and name == 'execute_genesy_tool':
        agents.append({'type': 'available', 'id': 'agent_FAKEPROD00000001', 'name': 'Sayla Production'})
    (state / ('deps_%s.json' % tid)).write_text(json.dumps({'agents': agents, 'has_more': False}))
PY
  : > "$tmp/state/log"
  [[ -z "$server" ]] || kill "$server" 2> /dev/null || true
  python3 "$tmp/fake.py" "$tmp/state" "$KEY" &
  server=$!
  for _ in $(seq 50); do [[ -s "$tmp/state/port" ]] && break; sleep 0.1; done
  [[ -s "$tmp/state/port" ]] || fail "fake provider did not start"
  BASE="http://127.0.0.1:$(cat "$tmp/state/port")"
}

# run <env> [--apply]: development reads .env.local-style key + id; the others a raw key file.
run() {
  local keyfile="$tmp/raw_key"
  [[ "$1" == development ]] && keyfile="$tmp/env.local"
  ELEVENLABS_API_BASE="$BASE" ASSISTANT_AGENT_KEY_FILE="$keyfile" ELEVENLABS_AGENT_ID="$AGENT" \
    ASSISTANT_VALIDATION_FILE="$tmp/validation.json" bash "$HERE/assistant-agent.sh" "$@" > "$tmp/out" 2>&1
}
rename() { python3 -c 'import json,sys; p=sys.argv[1]; a=json.load(open(p)); a["name"]=sys.argv[2]; json.dump(a,open(p,"w"))' "$tmp/state/agent.json" "$1"; }
patches() { grep -c '"method": "PATCH"' "$tmp/state/log" || true; }
no_secrets() {
  for secret in "$KEY" "$AGENT" voice_FAKEVOICE000001 tool_DISCOVERFAKE0001 tool_EXECUTEFAKE00001 \
    tool_OPENVIEWFAKE0001 tool_REPORTFAKE000001 tool_QUESTIONFAKE0001 tool_CREATED \
    agent_FAKEPROD00000001 hook_FAKESTAGING0001 hook_FAKEPRODUCTION01 doc_PRIVATE doc_UNRELATED fake-origin.test 'Old prompt'; do
    if grep -qF "$secret" "$tmp/out"; then fail "printed a private value: $secret"; fi
  done
}

# 1. Dry run: plain diff of governed fields only, no writes, no private values.
fixture 0
run development || fail "dry run failed"
grep -qF "conversation_config.conversation.max_duration_seconds: 600 → 1800" "$tmp/out" || fail "duration diff missing"
grep -qF "conversation_config.turn.silence_end_call_timeout: 60 → 180" "$tmp/out" || fail "silence diff missing"
grep -qE "conversation_config.agent.prompt.prompt: <24 chars sha256 [0-9a-f]{12}> → <[0-9]+ chars sha256 [0-9a-f]{12}>" "$tmp/out" || fail "prompt diff not summarised"
grep -qF "tool execute_genesy_tool: force_pre_tool_speech: true → false" "$tmp/out" || fail "tool diff missing"
grep -qF "tool execute_genesy_tool: pre_tool_speech: \"force\" → \"auto\"" "$tmp/out" || fail "pre_tool_speech diff missing"
if grep -q "discover_genesy_tools:\|require_origin_header\|voice_id\|call_limits\|allowlist\|tool_ids" "$tmp/out"; then fail "non-governed field in diff"; fi
grep -qF "dry run" "$tmp/out" || fail "dry run not labelled"
no_secrets
[[ "$(patches)" == 0 ]] || fail "dry run sent a PATCH"
cmp -s "$tmp/validation.start.json" "$tmp/validation.json" || fail "dry run changed the validation record"

# 2. Production apply needs the confirmation every time; refused before any request.
: > "$tmp/state/log"
run production --apply && fail "production applied without ASSISTANT_AGENT_CONFIRM"
grep -qF "ASSISTANT_AGENT_CONFIRM=production" "$tmp/out" || fail "refusal does not name the confirmation"
[[ ! -s "$tmp/state/log" ]] || fail "refused production run still called the provider"

# 3. Guards on inputs: non-loopback base, missing key, bad usage.
ELEVENLABS_API_BASE=http://example.com ASSISTANT_AGENT_KEY_FILE="$tmp/raw_key" ELEVENLABS_AGENT_ID="$AGENT" \
  bash "$HERE/assistant-agent.sh" staging > "$tmp/out" 2>&1 && fail "accepted a non-loopback API base"
ELEVENLABS_API_BASE="$BASE" ASSISTANT_AGENT_KEY_FILE="$tmp/missing" ELEVENLABS_AGENT_ID="$AGENT" \
  bash "$HERE/assistant-agent.sh" staging > "$tmp/out" 2>&1 && fail "ran without a key file"
grep -qF "ASSISTANT_AGENT_KEY_FILE" "$tmp/out" || fail "missing key message unhelpful"
bash "$HERE/assistant-agent.sh" nowhere > "$tmp/out" 2>&1 && fail "accepted an unknown environment"
bash "$HERE/assistant-agent.sh" staging --force > "$tmp/out" 2>&1 && fail "accepted an unknown flag"
[[ ! -s "$tmp/state/log" ]] || fail "guard failures still called the provider"

# 4. Development apply: PATCH carries only changed governed leaves; read-back passes; record written.
run development --apply || fail "development apply failed"
python3 - "$tmp/state" <<'PY' || fail "apply touched more than the governed diff"
import json, pathlib, sys
log = [json.loads(l) for l in (pathlib.Path(sys.argv[1]) / 'log').read_text().splitlines()]
patches = [e for e in log if e['method'] == 'PATCH']
agent = [e for e in patches if e['path'].startswith('/v1/convai/agents/')]
tools = [e for e in patches if e['path'].startswith('/v1/convai/tools/')]
assert len(agent) == 1 and len(tools) == 1, patches
assert tools[0]['path'] == '/v1/convai/tools/tool_EXECUTEFAKE00001'
body = agent[0]['body']
assert set(body) == {'conversation_config'}, body.keys()
cc = body['conversation_config']
prompt=cc['agent']['prompt']
assert prompt.pop('rag')=={'enabled':True,'optional_rag_enabled':True,'embedding_model':'multilingual_e5_large_instruct','knowledge_base_tool_info':{'enabled_strategies':['keyword','semantic']}}
kb=prompt.pop('knowledge_base')
assert len(kb)==22 and kb[0]=={'type':'text','id':'doc_UNRELATED','name':'Other document','usage_mode':'prompt'}
assert len({d['id'] for d in kb})==22 and all(d['usage_mode']=='auto' for d in kb[1:])
assert cc == {'agent': {'prompt': {'prompt': cc['agent']['prompt']['prompt']}},
              'conversation': {'max_duration_seconds': 1800}, 'turn': {'silence_end_call_timeout': 180}}, cc
tool = tools[0]['body']['tool_config']
assert tool['force_pre_tool_speech'] is False and tool['pre_tool_speech'] == 'auto'
assert tool['extra_server_field'] == 'kept' and tool['name'] == 'execute_genesy_tool'
live = json.loads((pathlib.Path(sys.argv[1]) / 'agent.json').read_text())
assert live['conversation_config']['tts']['voice_id'] == 'voice_FAKEVOICE000001'
assert live['platform_settings']['call_limits'] == {'daily_limit': 150}
assert live['conversation_config']['agent']['prompt']['rag']['max_documents_length']==12345
assert live['platform_settings']['auth']['require_origin_header'] is True
PY
grep -qF "read-back matches the template" "$tmp/out" || fail "no read-back confirmation"
no_secrets
python3 - "$HERE" "$tmp/validation.json" <<'PY' || fail "validation record not updated"
import hashlib, json, pathlib, re, sys
here = pathlib.Path(sys.argv[1]); ev = json.loads(pathlib.Path(sys.argv[2]).read_text())
tsha = hashlib.sha256((here / 'assistant-agent.template.json').read_bytes()).hexdigest()
dev = ev['provider']['applied']['development']
assert dev['versionId'] == 'agtvrsn_new0001' and dev['previousVersionId'] == 'agtvrsn_old0001', dev
assert dev['templateSha256'] == tsha and re.fullmatch('[0-9a-f]{64}', dev['governedSha256'])
assert ev['provider']['versionId'] == 'agtvrsn_new0001'
assert ev['provider']['templateSha256'] == tsha, 'observed template digest remained stale after read-back'
gate = ev['pendingGates']['agentTemplateAhead']
assert 'to: staging, production.' in gate and 'development (agtvrsn_new0001)' in gate, gate
PY

# 5. Second run is a no-op: nothing to send, record says it still matches.
: > "$tmp/state/log"
run development --apply || fail "no-op apply failed"
[[ "$(patches)" == 0 ]] || fail "no-op apply sent a PATCH"
grep -qF "matches the template" "$tmp/out" || fail "no-op not reported"

if grep -q '"method": "POST"' "$tmp/state/log"; then fail "no-op created documents or indexes"; fi
# 6. Same live agent recorded as staging, then production (confirmed): the gate closes.
run staging --apply && fail "applied to an agent whose name says another environment"
grep -qF "does not look like the staging agent" "$tmp/out" || fail "wrong-environment name not named"
rename "Sayla Staging"
run staging --apply || fail "staging record failed"
rename "Sayla Production"
ASSISTANT_AGENT_CONFIRM=production run production --apply || fail "confirmed production failed"
python3 - "$tmp/validation.json" <<'PY' || fail "gate not cleared after all three environments"
import json, sys
ev = json.load(open(sys.argv[1]))
assert 'agentTemplateAhead' not in ev['pendingGates'], ev['pendingGates']
assert set(ev['provider']['applied']) == {'development', 'staging', 'production'}
assert ev['provider']['stagingVersionId'] == ev['provider']['productionVersionId'] == 'agtvrsn_new0001'
PY

# 7. Shared tool: loud banner; staging apply refused without the production confirmation.
fixture 1
rename "Sayla Staging"
run staging --apply && fail "changed the shared tool without confirmation"
grep -qF "SHARED TOOL" "$tmp/out" || fail "no shared-tool banner"
grep -qF "Sayla Production" "$tmp/out" || fail "banner does not name the other agent"
[[ "$(patches)" == 0 ]] || fail "refused shared change still sent a PATCH"
no_secrets
ASSISTANT_AGENT_CONFIRM=production run staging --apply || fail "confirmed shared change failed"
grep -q '"path": "/v1/convai/tools/tool_EXECUTEFAKE00001"' <(grep PATCH "$tmp/state/log") || fail "shared tool not patched"

# 8. Provider drops a protected field: apply fails non-zero, record untouched.
fixture 0
echo drop_voice > "$tmp/state/mode"
run development --apply && fail "accepted a read-back that lost the voice"
grep -qF "conversation_config.tts.voice_id" "$tmp/out" || fail "lost protected field not named"
no_secrets
cmp -s "$tmp/validation.start.json" "$tmp/validation.json" || fail "failed apply wrote the record"

# 9. Provider ignores the PATCH: read-back mismatch fails non-zero.
fixture 0
echo ignore_patch > "$tmp/state/mode"
run development --apply && fail "accepted a read-back that differs from the template"
grep -qF "still differs" "$tmp/out" || fail "mismatch not reported"
cmp -s "$tmp/validation.start.json" "$tmp/validation.json" || fail "failed apply wrote the record"

# 10. Key through process substitution (the ssh path) and default env-file layout via GENESY_ROOT.
fixture 0
mkdir -p "$tmp/root/deploy/staging/secrets"
printf 'X=1\nELEVENLABS_AGENT_ID=%s\n' "$AGENT" > "$tmp/root/deploy/staging/.env.staging"
cp "$tmp/raw_key" "$tmp/root/deploy/staging/secrets/elevenlabs_api_key"
GENESY_ROOT="$tmp/root" ELEVENLABS_API_BASE="$BASE" ASSISTANT_VALIDATION_FILE="$tmp/validation.json" \
  bash "$HERE/assistant-agent.sh" staging > "$tmp/out" 2>&1 || fail "default staging layout failed"
grep -qF "max_duration_seconds: 600 → 1800" "$tmp/out" || fail "default layout dry run wrong"
ELEVENLABS_API_BASE="$BASE" ASSISTANT_AGENT_KEY_FILE=<(cat "$tmp/raw_key") \
  ASSISTANT_AGENT_ENV_FILE=<(printf 'ELEVENLABS_AGENT_ID=%s\n' "$AGENT") \
  bash "$HERE/assistant-agent.sh" staging > "$tmp/out" 2>&1 || fail "process-substituted key failed"
no_secrets

# 11. A new template tool (P4 open_flow_view) is missing on the agent: the dry run says it will be created and
# attached; --apply creates it for this agent only, attaches it next to the others, reads it back and records it.
fixture 0 open_flow_view
run development || fail "dry run with a missing tool failed"
grep -qF "tool open_flow_view: create + attach" "$tmp/out" || fail "dry run does not announce the new tool"
if grep -q '"method": "\(POST\|PATCH\)"' "$tmp/state/log"; then fail "dry run wrote"; fi
no_secrets
run development --apply || fail "apply with a missing tool failed"
python3 - "$HERE" "$tmp/state" "$tmp/validation.json" <<'PY' || fail "new tool not created, attached and recorded"
import json, pathlib, sys
here, state, record = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2]), pathlib.Path(sys.argv[3])
log = [json.loads(l) for l in (state / 'log').read_text().splitlines()]
posts = [e for e in log if e['method'] == 'POST' and '/knowledge-base/' not in e['path']]
assert [e['path'] for e in posts] == ['/v1/convai/tools'], posts
template = json.loads((here / 'assistant-agent.template.json').read_text())
wanted = next(t for t in template['clientTools'] if t['name'] == 'open_flow_view')
assert posts[0]['body'] == {'tool_config': wanted}, posts[0]['body']
agent = json.loads((state / 'agent.json').read_text())
ids = agent['conversation_config']['agent']['prompt']['tool_ids']
assert ids[:4] == ['tool_DISCOVERFAKE0001', 'tool_EXECUTEFAKE00001', 'tool_REPORTFAKE000001', 'tool_QUESTIONFAKE0001'] and ids[4].startswith('tool_CREATED') and len(ids) == 5, ids
ev = json.loads(record.read_text())
assert ev['provider']['applied']['development']['createdTools'] == ['open_flow_view'], ev['provider']['applied']['development']
PY
grep -qF "read-back matches the template" "$tmp/out" || fail "no read-back after creating the tool"
no_secrets
: > "$tmp/state/log"
run development --apply || fail "second apply after creating the tool failed"
if grep -q '"method": "POST"' "$tmp/state/log"; then fail "created the tool twice"; fi

# Runtime webhook binding stays out of the sanitized template and dry runs never write.
fixture 0
rename "Sayla Staging"
ASSISTANT_AGENT_WEBHOOK_ID=hook_FAKESTAGING0001 run staging || fail "webhook dry run failed"
grep -qF "platform_settings.workspace_overrides.webhooks.post_call_webhook_id" "$tmp/out" || fail "webhook diff missing"
no_secrets
[[ "$(patches)" == 0 ]] || fail "webhook dry run wrote"
cmp -s "$tmp/validation.start.json" "$tmp/validation.json" || fail "webhook dry run changed evidence"
ASSISTANT_AGENT_WEBHOOK_ID=hook_FAKESTAGING0001 run staging --apply || fail "webhook apply failed"
python3 - "$HERE" "$tmp/state" "$tmp/validation.json" <<'PY' || fail "webhook leaves/evidence incorrect"
import hashlib,json,pathlib,sys
here,state,record=map(pathlib.Path,sys.argv[1:])
wanted={'post_call_webhook_id':'hook_FAKESTAGING0001','events':['transcript'],'transcript_format':'json','exclude_transcript':False,'send_audio':False}
live=json.loads((state/'agent.json').read_text())
assert live['platform_settings']['workspace_overrides']['webhooks']==wanted
log=[json.loads(line) for line in (state/'log').read_text().splitlines()]
patch=next(e['body'] for e in log if e['method']=='PATCH' and e['path'].startswith('/v1/convai/agents/'))
assert patch['platform_settings']['workspace_overrides']['webhooks']==wanted
ev=json.loads(record.read_text())['provider']
assert ev['templateSha256']==hashlib.sha256((here/'assistant-agent.template.json').read_bytes()).hexdigest()
assert ev['applied']['staging']['webhookConfigured'] is True
assert 'hook_FAKE' not in json.dumps(ev['applied']['staging'])
PY
no_secrets
: > "$tmp/state/log"
ASSISTANT_AGENT_WEBHOOK_ID=hook_FAKESTAGING0001 run staging --apply || fail "webhook no-op failed"
[[ "$(patches)" == 0 ]] || fail "webhook no-op wrote"

# Invalid IDs/configurations fail before mutations; provider read-back remains mandatory.
for bad in '' '../foreign' missing_hook hook_FAKEPRODUCTION01; do
  fixture 0; rename "Sayla Staging"
  ASSISTANT_AGENT_WEBHOOK_ID="$bad" run staging --apply && fail "accepted invalid/mismatched webhook"
  [[ "$(patches)" == 0 ]] || fail "invalid webhook mutated agent"
done
fixture 0
ASSISTANT_AGENT_WEBHOOK_ID=hook_FAKESTAGING0001 run development --apply && fail "accepted development webhook override"
[[ "$(patches)" == 0 ]] || fail "development webhook mutated agent"
for field in auth_type is_disabled is_auto_disabled webhook_url; do
  fixture 0; rename "Sayla Staging"
  python3 - "$tmp/state/webhooks.json" "$field" <<'PY'
import json,sys
p,field=sys.argv[1:]; value=json.load(open(p))
value['webhooks'][0][field]={'auth_type':'basic','is_disabled':True,'is_auto_disabled':True,'webhook_url':'http://staging-office.genesy.app/api/voice/history-webhook'}[field]
json.dump(value,open(p,'w'))
PY
  ASSISTANT_AGENT_WEBHOOK_ID=hook_FAKESTAGING0001 run staging --apply && fail "accepted unsafe webhook $field"
  [[ "$(patches)" == 0 ]] || fail "unsafe webhook mutated agent"
done
fixture 0; rename "Sayla Production"
ASSISTANT_AGENT_CONFIRM=production ASSISTANT_AGENT_WEBHOOK_ID=hook_FAKEPRODUCTION01 run production --apply || fail "production webhook failed"
no_secrets
fixture 0; rename "Sayla Staging"; echo drop_webhook > "$tmp/state/mode"
ASSISTANT_AGENT_WEBHOOK_ID=hook_FAKESTAGING0001 run staging --apply && fail "ignored webhook read-back mismatch"
cmp -s "$tmp/validation.start.json" "$tmp/validation.json" || fail "webhook mismatch wrote evidence"

# Do not silently switch unrelated automatic knowledge to a different embedding model.
fixture 0
python3 - "$tmp/state/agent.json" <<'PYTEST'
import json, sys
p=sys.argv[1]
a=json.load(open(p))
prompt=a['conversation_config']['agent']['prompt']
prompt['knowledge_base'][0]['usage_mode']='auto'
prompt['rag']={'enabled':True,'embedding_model':'e5_mistral_7b_instruct'}
json.dump(a,open(p,'w'))
PYTEST
run development --apply && fail "changed the embedding model of an unrelated binding"
if grep -q '"method": "\(POST\|PATCH\)"' "$tmp/state/log"; then fail "model conflict wrote"; fi

# Failed indexing and text mismatches must leave the agent and evidence alone.
fixture 0
echo fail_index > "$tmp/state/mode"
run development --apply && fail "failed index accepted"
grep -q 'indexing failed' "$tmp/out" || fail "indexing failure not explained"
[[ "$(patches)" == 0 ]] || fail "failed index changed the agent"
cmp -s "$tmp/validation.start.json" "$tmp/validation.json" || fail "failed index wrote evidence"
echo tamper > "$tmp/state/mode"
run development --apply && fail "trusted a copied guide name"
grep -q 'content differs' "$tmp/out" || fail "guide content mismatch not detected"
[[ "$(patches)" == 0 ]] || fail "guide mismatch changed the agent"
no_secrets

# Stale bindings are replaced without deleting old documents. Detach touches only managed guides.
fixture 0
run development --apply || fail "guide staging failed"
: > "$tmp/state/log"
ASSISTANT_AGENT_KNOWLEDGE=detach run development || fail "detach dry run failed"
if grep -q '"method": "\(POST\|PATCH\)"' "$tmp/state/log"; then fail "detach dry run wrote"; fi
ASSISTANT_AGENT_KNOWLEDGE=detach run development --apply || fail "guide rollback failed"
python3 - "$tmp/state" "$tmp/validation.json" <<'PYTEST' || fail "rollback changed unrelated bindings or deleted documents"
import json,pathlib,sys
state=pathlib.Path(sys.argv[1])
agent=json.loads((state/'agent.json').read_text())
assert [b['id'] for b in agent['conversation_config']['agent']['prompt']['knowledge_base']]==['doc_UNRELATED']
assert len(list(state.glob('doc_*.json')))==21
evidence=json.load(open(sys.argv[2]))
assert evidence['provider']['applied']['development']['knowledgeDocuments']==0
assert 'agentKnowledgeAhead' in evidence['pendingGates']
PYTEST
run development --apply || fail "reattach failed"
if grep -q '"method": "POST"' "$tmp/state/log"; then fail "reattach recreated documents"; fi
no_secrets

echo "assistant-agent-publish.test.sh: all tests passed"
